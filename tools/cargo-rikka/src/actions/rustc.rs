use std::sync::Arc;

use anyhow::{Context, Result};

use super::{Action, PROGRAMS, ROOT, owned};
use crate::plan::{Directives, Mode, Package, Placed, Plan, Unit};
use crate::toolchain::{Image, Linkage, Toolchain};
use crate::tree::{File, Folder};

pub(crate) const ARTIFACTS: &str = "deps";
const SCRIPTS: &str = "out";
const DOCUMENTS: &str = "doc";
const LINK_CPUS: usize = 2;

const EVERY_CRATE: [&str; 2] = ["-Zunstable-options", "-Zembed-metadata=no"];
const UNREPEATABLE_FRONTEND: &str = "--jobs-frontend=3";
const MEMBERS: [&str; 2] = ["-Zshare-generics=y", "-Zmir-move-elimination=yes"];
const PORTABLE: &str = "-Ztranslate-remapped-path-to-local-path=no";
const CRANELIFT: &str = "cranelift";

const UNTIL_METADATA: &str = r#"
exec 3< <(exec "$@" 2>&1 >/dev/null)
rustc=$!
while IFS= read -r line <&3; do
    case $line in
    *'"emit":"metadata"'*)
        kill -KILL "$rustc"
        exit 0
        ;;
    esac
    printf '%s\n' "$line" >&2
done
wait "$rustc"
"#;

const WITHOUT_TRAPS: &str = r#"
"$@" || exit
grep -qF rustc_codegen_cranelift/issues/171 "$0" || exit 0
echo "Cranelift turned these intrinsics into aborting traps; give the package codegen-backend = \"llvm\":" >&2
grep -ahoE 'llvm\.[A-Za-z0-9_.]+ is not yet supported' "$0" | sort -u >&2
exit 1
"#;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Emit {
    Interface,
    Object,
    Linked,
    Lint,
    Document,
}

#[derive(Clone, Debug)]
pub(crate) struct Artifact {
    pub(crate) path: String,
    pub(crate) file: File,
}

#[derive(Clone, Debug)]
pub(crate) struct ScriptRun {
    pub(crate) directives: Arc<Directives>,
    pub(crate) path: String,
    pub(crate) folder: Arc<Folder>,
}

#[derive(Debug, Default)]
pub(crate) struct Inputs {
    pub(crate) interfaces: Vec<(usize, Artifact)>,
    pub(crate) objects: Vec<(usize, Artifact)>,
    pub(crate) script: Option<ScriptRun>,
    pub(crate) scripts: Vec<ScriptRun>,
}

pub(crate) fn script_folder(plan: &Plan, index: usize) -> String {
    format!("{SCRIPTS}/{}", plan.ids[index])
}

pub(crate) fn output(plan: &Plan, index: usize, emit: Emit) -> String {
    let unit = &plan.units[index];
    let id = &plan.ids[index];
    let name = unit.target.crate_name();
    let suffix = match plan.is_for_windows(index) {
        true => ".exe",
        false => "",
    };
    match emit {
        Emit::Interface => format!("{ARTIFACTS}/lib{name}-{id}.rmeta"),
        Emit::Object => format!("{ARTIFACTS}/lib{name}-{id}.rlib"),
        Emit::Linked if unit.target.is_proc_macro() => format!("{ARTIFACTS}/lib{name}-{id}.so"),
        Emit::Linked => format!("{ARTIFACTS}/{name}-{id}{suffix}"),
        Emit::Lint => format!("{ARTIFACTS}/lint-{name}-{id}.rmeta"),
        Emit::Document => DOCUMENTS.to_owned(),
    }
}

pub(crate) fn compile(
    plan: &Plan,
    toolchain: &Toolchain,
    index: usize,
    emit: Emit,
    inputs: &Inputs,
) -> Result<Action> {
    let unit = &plan.units[index];
    let placed = plan.placed(index);
    let output = output(plan, index, emit);
    let uses_cranelift = uses_cranelift(unit);

    let program = match emit {
        Emit::Lint => "clippy-driver",
        Emit::Document => "rustdoc",
        _ => "rustc",
    };
    let wrapper = match emit {
        Emit::Interface => Some((UNTIL_METADATA, "rustc")),
        Emit::Object | Emit::Linked if uses_cranelift => Some((WITHOUT_TRAPS, output.as_str())),
        _ => None,
    };
    let mut arguments = match wrapper {
        Some((script, name)) => [&toolchain.bash, "-c", script, name]
            .map(str::to_owned)
            .to_vec(),
        None => Vec::new(),
    };
    arguments.push(toolchain.program_text(program));
    arguments.extend(described_crate(plan, index, emit)?);
    match emit {
        Emit::Document => {
            arguments
                .extend(["-Zunstable-options", "-Dwarnings", "-o", DOCUMENTS].map(str::to_owned));
        }
        _ => arguments.extend(code_flags(plan, toolchain, index, emit)),
    }
    match (placed.member, emit) {
        (false, _) => arguments.push("--cap-lints=allow".to_owned()),
        (true, Emit::Document) => {}
        (true, _) => {
            arguments.extend(plan.lints.iter().cloned());
            if emit == Emit::Lint {
                arguments.push("-Dwarnings".to_owned());
                arguments.push("--force-warn=unused_crate_dependencies".to_owned());
            }
        }
    }
    arguments.extend(dependency_flags(unit, inputs));
    arguments.extend(script_flags(emit, inputs));
    if emit == Emit::Linked {
        arguments.extend(match plan.is_for_windows(index) {
            true => toolchain.windows_link_flags(),
            false => toolchain.link_flags(),
        });
        let is_host = unit.target.is_proc_macro() || unit.target.is("custom-build");
        let runs_here = placed.member && unit.target.is("custom-build");
        if (!is_host || runs_here) && !plan.is_for_windows(index) {
            let linkage = match is_host {
                true => Linkage::Session,
                false => plan.variant.linkage,
            };
            arguments.push(toolchain.linkage_flag(linkage));
        }
    }

    let mut action = Action::new(label(unit, placed, emit), arguments);
    action.outputs = vec![output.clone()];
    match (
        &placed.tests,
        unit.mode == Mode::Test || unit.target.is("bench"),
    ) {
        (Some(tests), true) => {
            action.lend(&placed.folder, tests)?;
            action.borrow(&placed.borrowed)?;
            if let Some(borrowed) = placed.borrowed_by_test.get(&unit.target.name) {
                action.borrow(borrowed)?;
            }
        }
        _ => action.add_code(placed)?,
    }
    for (_, artifact) in inputs.interfaces.iter().chain(&inputs.objects) {
        action.inputs.insert_file(&artifact.path, artifact.file)?;
    }
    for script in inputs.script.iter().chain(&inputs.scripts) {
        action.lend(&script.path, &script.folder)?;
    }
    action.environment = environment(plan, index, inputs);
    if emit == Emit::Linked {
        action.cpus = LINK_CPUS;
        action.environment.extend(match plan.is_for_windows(index) {
            true => toolchain.windows_environment(),
            false => toolchain.environment(),
        });
    } else if wrapper.is_some() {
        action
            .environment
            .push(("PATH".to_owned(), toolchain.path.clone()));
    }
    if plan.is_for_windows(index) {
        action.image = Image::Cross;
    }
    if placed.member && !plan.variant.release && matches!(emit, Emit::Interface | Emit::Object) {
        action.incremental = Some(plan.ids[index].clone());
    }
    Ok(action)
}

fn described_crate(plan: &Plan, index: usize, emit: Emit) -> Result<Vec<String>> {
    let unit = &plan.units[index];
    let placed = plan.placed(index);
    let package = plan.package(index);
    let mut arguments = vec![
        format!("--crate-name={}", unit.target.crate_name()),
        format!("--edition={}", unit.target.edition),
        source_path(plan, unit, placed, package)?,
        "--error-format=json".to_owned(),
        match emit {
            Emit::Document => "--json=diagnostic-rendered-ansi",
            _ => "--json=artifacts,diagnostic-rendered-ansi",
        }
        .to_owned(),
    ];
    match unit.mode {
        Mode::Test => arguments.push("--test".to_owned()),
        _ => {
            let kinds = &unit.target.crate_types;
            let is_rust_library = |kind: &&String| matches!(kind.as_str(), "lib" | "rlib");
            let library = kinds.iter().find(is_rust_library);
            match library {
                Some(kind) => arguments.push(format!("--crate-type={kind}")),
                None => {
                    arguments.extend(kinds.iter().map(|kind| format!("--crate-type={kind}")));
                }
            }
        }
    }
    if let Some(target) = &unit.platform {
        arguments.push(format!("--target={target}"));
    }
    for feature in &unit.features {
        arguments.push(format!("--cfg=feature=\"{feature}\""));
    }
    let known: Vec<String> = package
        .features
        .keys()
        .map(|feature| format!("\"{feature}\""))
        .collect();
    arguments.push("--check-cfg=cfg(docsrs,test)".to_owned());
    arguments.push(format!(
        "--check-cfg=cfg(feature, values({}))",
        known.join(", ")
    ));
    if unit.target.is_proc_macro() {
        arguments.push("--extern=proc_macro".to_owned());
    }
    Ok(arguments)
}

fn code_flags(plan: &Plan, toolchain: &Toolchain, index: usize, emit: Emit) -> Vec<String> {
    let unit = &plan.units[index];
    let profile = &unit.profile;
    let id = &plan.ids[index];
    let test = unit.mode == Mode::Test;
    let mut flags: Vec<String> = EVERY_CRATE.map(str::to_owned).to_vec();
    if !matches!(emit, Emit::Interface | Emit::Object) {
        flags.push(UNREPEATABLE_FRONTEND.to_owned());
    }
    flags.push(format!("--remap-path-prefix={ROOT}=."));
    flags.push(format!("-Cmetadata={id}"));
    flags.push(format!("-Cextra-filename=-{id}"));
    flags.push(match emit {
        Emit::Lint => format!("--emit=metadata={}", output(plan, index, emit)),
        Emit::Linked => format!("--emit=link={}", output(plan, index, emit)),
        _ => format!(
            "--emit=metadata={},link={}",
            output(plan, index, Emit::Interface),
            output(plan, index, Emit::Object)
        ),
    });
    if plan.is_for_windows(index) {
        flags.push(format!("--sysroot={}", toolchain.rust_cross.display()));
        flags.push("-Ctarget-feature=+crt-static".to_owned());
    } else if emit == Emit::Lint {
        flags.push(format!("--sysroot={}", toolchain.rust.display()));
    }
    if unit.target.is_proc_macro() {
        flags.push("-Cprefer-dynamic".to_owned());
    }
    if plan.placed(index).member {
        flags.extend(MEMBERS.map(str::to_owned));
    }
    if plan.variant.linkage == Linkage::Portable {
        flags.push(PORTABLE.to_owned());
    }

    let opt_level = match test && !plan.variant.release {
        true => "0",
        false => &profile.opt_level,
    };
    flags.push(format!("-Copt-level={opt_level}"));
    if let Some(level) = profile.debuginfo() {
        flags.push(format!("-Cdebuginfo={level}"));
    }
    if uses_cranelift(unit) {
        flags.push(format!("-Zcodegen-backend={CRANELIFT}"));
    }
    if let Some(units) = profile.codegen_units {
        flags.push(format!("-Ccodegen-units={units}"));
    }
    let switch = |on: bool| if on { "on" } else { "off" };
    flags.push(format!(
        "-Cdebug-assertions={}",
        switch(profile.debug_assertions)
    ));
    flags.push(format!(
        "-Coverflow-checks={}",
        switch(profile.overflow_checks)
    ));
    if profile.panic != "unwind" && !test {
        flags.push(format!("-Cpanic={}", profile.panic));
    }
    let is_host = unit.target.is_proc_macro() || unit.target.is("custom-build");
    if plan.bitcode_only.contains(&index) {
        flags.push("-Clinker-plugin-lto".to_owned());
    } else if !profile.has_lto() {
        flags.push("-Cembed-bitcode=no".to_owned());
    } else if emit == Emit::Linked && !is_host {
        flags.push(format!("-Clto={}", profile.lto));
    }
    if emit == Emit::Linked && profile.strip.level() != "none" {
        flags.push(format!("-Cstrip={}", profile.strip.level()));
    }
    flags
}

fn uses_cranelift(unit: &Unit) -> bool {
    unit.profile.codegen_backend.as_deref() == Some(CRANELIFT)
        && unit.mode != Mode::Test
        && unit.platform.is_none()
}

fn dependency_flags(unit: &Unit, inputs: &Inputs) -> Vec<String> {
    let mut flags = vec![format!("-Ldependency={ARTIFACTS}")];
    for dependency in &unit.dependencies {
        let found = |artifacts: &[(usize, Artifact)]| {
            artifacts
                .iter()
                .find(|(unit, _)| *unit == dependency.index)
                .map(|(_, artifact)| artifact.path.clone())
        };
        for path in [found(&inputs.interfaces), found(&inputs.objects)]
            .into_iter()
            .flatten()
        {
            flags.push(format!("--extern={}={path}", dependency.extern_crate_name));
        }
    }
    flags
}

fn script_flags(emit: Emit, inputs: &Inputs) -> Vec<String> {
    let mut flags = Vec::new();
    if let Some(script) = &inputs.script {
        let directives = &script.directives;
        flags.extend(directives.cfgs.iter().map(|cfg| format!("--cfg={cfg}")));
        flags.extend(
            directives
                .check_cfgs
                .iter()
                .map(|cfg| format!("--check-cfg={cfg}")),
        );
        if emit != Emit::Document {
            flags.extend(directives.searches.iter().map(|path| format!("-L{path}")));
            flags.extend(directives.libraries.iter().map(|name| format!("-l{name}")));
        }
        if emit == Emit::Linked {
            flags.extend(
                directives
                    .link_arguments
                    .iter()
                    .map(|argument| format!("-Clink-arg={argument}")),
            );
        }
    }
    if emit == Emit::Linked {
        let searches = inputs
            .scripts
            .iter()
            .flat_map(|script| &script.directives.searches);
        flags.extend(searches.map(|path| format!("-L{path}")));
    }
    flags
}

fn environment(plan: &Plan, index: usize, inputs: &Inputs) -> Vec<(String, String)> {
    let unit = &plan.units[index];
    let mut environment = package_environment(plan.placed(index), plan.package(index));
    environment.push(("CARGO_CRATE_NAME".to_owned(), unit.target.crate_name()));
    if unit.target.is("bin") {
        environment.push(("CARGO_BIN_NAME".to_owned(), unit.target.name.clone()));
    }
    if unit.mode == Mode::Test {
        for dependency in &unit.dependencies {
            let program = &plan.units[dependency.index].target;
            if program.is("bin") {
                environment.push((
                    format!("CARGO_BIN_EXE_{}", program.name),
                    format!("{ROOT}/{PROGRAMS}/{}", program.name),
                ));
            }
        }
    }
    if let Some(script) = &inputs.script {
        environment.push(("OUT_DIR".to_owned(), format!("{ROOT}/{}", script.path)));
        environment.extend(script.directives.environment.iter().cloned());
    }
    environment.extend(owned([("SOURCE_DATE_EPOCH", "0")]));
    environment
}

fn source_path(plan: &Plan, unit: &Unit, placed: &Placed, package: &Package) -> Result<String> {
    let source = &unit.target.src_path;
    let lies_outside = || format!("{} lies outside its package", source.display());
    if placed.member {
        let inside = source.strip_prefix(&plan.root).with_context(lies_outside)?;
        return Ok(inside.to_string_lossy().into_owned());
    }
    let inside = source
        .strip_prefix(package.root()?)
        .with_context(lies_outside)?;
    Ok(format!("{}/{}", placed.folder, inside.display()))
}

pub(crate) fn package_environment(placed: &Placed, package: &Package) -> Vec<(String, String)> {
    let (numbers, pre) = package
        .version
        .split_once('+')
        .map_or(package.version.as_str(), |(version, _)| version)
        .split_once('-')
        .unwrap_or((package.version.split('+').next().unwrap_or_default(), ""));
    let mut numbers = numbers.split('.');
    let mut number = || numbers.next().unwrap_or_default().to_owned();
    let text = |value: &Option<String>| value.clone().unwrap_or_default();
    [
        ("CARGO_MANIFEST_DIR", format!("{ROOT}/{}", placed.folder)),
        (
            "CARGO_MANIFEST_PATH",
            format!("{ROOT}/{}/Cargo.toml", placed.folder),
        ),
        ("CARGO_PKG_NAME", package.name.clone()),
        ("CARGO_PKG_VERSION", package.version.clone()),
        ("CARGO_PKG_VERSION_MAJOR", number()),
        ("CARGO_PKG_VERSION_MINOR", number()),
        ("CARGO_PKG_VERSION_PATCH", number()),
        ("CARGO_PKG_VERSION_PRE", pre.to_owned()),
        ("CARGO_PKG_AUTHORS", package.authors.join(":")),
        ("CARGO_PKG_DESCRIPTION", text(&package.description)),
        ("CARGO_PKG_HOMEPAGE", text(&package.homepage)),
        ("CARGO_PKG_REPOSITORY", text(&package.repository)),
        ("CARGO_PKG_LICENSE", text(&package.license)),
        ("CARGO_PKG_LICENSE_FILE", text(&package.license_file)),
        ("CARGO_PKG_README", text(&package.readme)),
        ("CARGO_PKG_RUST_VERSION", text(&package.rust_version)),
    ]
    .map(|(name, value)| (name.to_owned(), value))
    .to_vec()
}

fn label(unit: &Unit, placed: &Placed, emit: Emit) -> String {
    let verb = match emit {
        Emit::Interface => "check",
        Emit::Object => "compile",
        Emit::Linked => "link",
        Emit::Lint => "lint",
        Emit::Document => "document",
    };
    format!("{verb} {}", describe(unit, placed))
}

pub(crate) fn describe(unit: &Unit, placed: &Placed) -> String {
    match unit.mode {
        Mode::Test => format!("{}:{}", placed.name, unit.target.name),
        _ if unit.target.is("custom-build") => format!("{}'s build script", placed.name),
        _ if unit.target.is("bin") && unit.target.name != placed.name => {
            format!("{}:{}", placed.name, unit.target.name)
        }
        _ => placed.name.clone(),
    }
}
