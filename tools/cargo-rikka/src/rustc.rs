use std::sync::Arc;

use anyhow::{Context, Result};

use crate::action::{Action, ROOT};
use crate::cargo::{Mode, Package, Unit};
use crate::plan::{Node, Placed, Plan};
use crate::script::Directives;
use crate::toolchain::Toolchain;
use crate::tree::{File, Folder, Tree};

pub(crate) const ARTIFACTS: &str = "deps";
pub(crate) const PROGRAMS: &str = "bin";
const SCRIPTS: &str = "out";

const EVERY_CRATE: [&str; 3] = [
    "-Zunstable-options",
    "--jobs-frontend=3",
    "-Zembed-metadata=no",
];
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

const SCRATCH: &str = r#"
scratch="$(mktemp -d /tmp/rikka-test.XXXXXX)"
mkdir -p "$scratch"/{home,config,data,state,cache,runtime,tmp,system}
chmod 700 "$scratch/runtime"
export HOME="$scratch/home" TMPDIR="$scratch/tmp"
export XDG_CONFIG_HOME="$scratch/config" XDG_DATA_HOME="$scratch/data"
export XDG_STATE_HOME="$scratch/state" XDG_CACHE_HOME="$scratch/cache"
export XDG_CONFIG_DIRS="$scratch/system" XDG_RUNTIME_DIR="$scratch/runtime"
export DBUS_SYSTEM_BUS_ADDRESS="unix:path=$scratch/runtime/no-system-bus"
status=0
"$@" || status=$?
rm -rf "$scratch"
exit "$status"
"#;

const MEMBERS: [&str; 2] = ["-Zshare-generics=y", "-Zmir-move-elimination=yes"];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Emit {
    Interface,
    Object,
    Linked,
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
    match emit {
        Emit::Interface => format!("{ARTIFACTS}/lib{name}-{id}.rmeta"),
        Emit::Object => format!("{ARTIFACTS}/lib{name}-{id}.rlib"),
        Emit::Linked if unit.target.is_proc_macro() => format!("{ARTIFACTS}/lib{name}-{id}.so"),
        Emit::Linked => format!("{ARTIFACTS}/{name}-{id}"),
    }
}

pub(crate) fn compile(
    plan: &Plan,
    toolchain: &Toolchain,
    lints: &[String],
    index: usize,
    emit: Emit,
    inputs: &Inputs,
) -> Result<Action> {
    let unit = &plan.units[index];
    let placed = plan.placed(index);
    let id = &plan.ids[index];
    let output = output(plan, index, emit);

    let mut arguments = match emit {
        Emit::Interface => vec![
            toolchain.bash.clone(),
            "-c".to_owned(),
            UNTIL_METADATA.to_owned(),
            "rustc".to_owned(),
        ],
        Emit::Object | Emit::Linked => Vec::new(),
    };
    arguments.push(toolchain.rustc());
    let mut push = |argument: String| arguments.push(argument);
    push(format!("--crate-name={}", unit.target.crate_name()));
    push(format!("--edition={}", unit.target.edition));
    push(source_path(unit, placed)?);
    push("--error-format=json".to_owned());
    push("--json=artifacts,diagnostic-rendered-ansi".to_owned());
    push(format!("--remap-path-prefix={ROOT}=."));
    push(format!("-Cmetadata={id}"));
    push(format!("-Cextra-filename=-{id}"));
    EVERY_CRATE.iter().for_each(|flag| push((*flag).to_owned()));

    match unit.mode {
        Mode::Test => push("--test".to_owned()),
        _ => unit
            .target
            .crate_types
            .iter()
            .for_each(|kind| push(format!("--crate-type={kind}"))),
    }
    match emit {
        Emit::Interface | Emit::Object => push(format!(
            "--emit=metadata={},link={}",
            self::output(plan, index, Emit::Interface),
            self::output(plan, index, Emit::Object)
        )),
        Emit::Linked => push(format!("--emit=link={output}")),
    }
    if unit.target.is_proc_macro() {
        push("-Cprefer-dynamic".to_owned());
        push("--extern=proc_macro".to_owned());
    }
    profile_flags(unit, emit).into_iter().for_each(&mut push);
    match placed.member {
        true => {
            MEMBERS.iter().for_each(|flag| push((*flag).to_owned()));
            lints.iter().cloned().for_each(&mut push);
        }
        false => push("--cap-lints=allow".to_owned()),
    }

    for feature in &unit.features {
        push(format!("--cfg=feature=\"{feature}\""));
    }
    push("--check-cfg=cfg(docsrs,test)".to_owned());
    let known: Vec<String> = placed
        .package
        .features
        .keys()
        .map(|feature| format!("\"{feature}\""))
        .collect();
    push(format!(
        "--check-cfg=cfg(feature, values({}))",
        known.join(", ")
    ));

    push(format!("-Ldependency={ARTIFACTS}"));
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
            push(format!("--extern={}={path}", dependency.extern_crate_name));
        }
    }
    if let Some(script) = &inputs.script {
        let directives = &script.directives;
        for cfg in &directives.cfgs {
            push(format!("--cfg={cfg}"));
        }
        for cfg in &directives.check_cfgs {
            push(format!("--check-cfg={cfg}"));
        }
        for search in &directives.searches {
            push(format!("-L{search}"));
        }
        for library in &directives.libraries {
            push(format!("-l{library}"));
        }
        if emit == Emit::Linked {
            for argument in &directives.link_arguments {
                push(format!("-Clink-arg={argument}"));
            }
        }
    }
    if emit == Emit::Linked {
        for script in &inputs.scripts {
            for search in &script.directives.searches {
                push(format!("-L{search}"));
            }
        }
        toolchain.link_flags().into_iter().for_each(&mut push);
        let runs_here = placed.member || !unit.target.is("custom-build");
        if runs_here && !unit.target.is_proc_macro() {
            push(toolchain.runpath_flag());
        }
    }

    let mut tree = Tree::default();
    let mut lent = Vec::new();
    sources(unit, placed, &mut tree, &mut lent)?;
    for (_, artifact) in inputs.interfaces.iter().chain(&inputs.objects) {
        tree.insert_file(&artifact.path, artifact.file)?;
    }
    for script in inputs.script.iter().chain(&inputs.scripts) {
        tree.insert_folder(&script.path, script.folder.digest)?;
        lent.push(script.folder.clone());
    }

    let mut environment = package_environment(placed);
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
    environment.push(("SOURCE_DATE_EPOCH".to_owned(), "0".to_owned()));
    if emit == Emit::Linked {
        environment.extend(toolchain.environment());
    }

    let kind = match emit {
        Emit::Interface => "check",
        Emit::Object => "build",
        Emit::Linked => "link",
    };
    Ok(Action {
        label: format!("{kind} {}", describe(unit, placed)),
        arguments,
        environment,
        inputs: tree,
        lent,
        outputs: vec![output],
    })
}

#[derive(Clone, Debug)]
pub(crate) enum Part {
    Whole,
    Shard { index: usize, count: usize },
    Rest(Arc<Folder>),
}

pub(crate) fn run_script(
    plan: &Plan,
    toolchain: &Toolchain,
    cfg: &[(String, Option<String>)],
    index: usize,
    program: &Artifact,
    links: &[(String, Arc<Directives>, ScriptRun)],
    part: &Part,
) -> Result<Action> {
    let unit = &plan.units[index];
    let placed = plan.placed(index);
    let folder = script_folder(plan, index);

    let mut tree = Tree::default();
    let mut lent = Vec::new();
    sources(unit, placed, &mut tree, &mut lent)?;
    tree.insert_file(&program.path, program.file)?;

    let mut environment = package_environment(placed);
    let mut set = |name: &str, value: String| environment.push((name.to_owned(), value));
    set("OUT_DIR", format!("{ROOT}/{folder}"));
    set("TARGET", "x86_64-unknown-linux-gnu".to_owned());
    set("HOST", "x86_64-unknown-linux-gnu".to_owned());
    set("NUM_JOBS", "3".to_owned());
    set("OPT_LEVEL", unit.profile.opt_level.clone());
    set("DEBUG", unit.profile.debuginfo().is_some().to_string());
    set(
        "PROFILE",
        match unit.profile.opt_level.as_str() {
            "3" => "release",
            _ => "debug",
        }
        .to_owned(),
    );
    set("RUSTC", toolchain.rustc());
    set(
        "RUSTDOC",
        toolchain.program("rustdoc").to_string_lossy().into_owned(),
    );
    set("CARGO_ENCODED_RUSTFLAGS", String::new());
    set("SOURCE_DATE_EPOCH", "0".to_owned());
    set("VERGEN_IDEMPOTENT", "1".to_owned());
    if let Some(links) = &placed.package.links {
        set("CARGO_MANIFEST_LINKS", links.clone());
    }
    for feature in &unit.features {
        set(
            &format!("CARGO_FEATURE_{}", envify(feature)),
            "1".to_owned(),
        );
    }
    set("CARGO_CFG_FEATURE", unit.features.join(","));
    if unit.profile.debug_assertions {
        set("CARGO_CFG_DEBUG_ASSERTIONS", String::new());
    }
    let mut names: Vec<&str> = cfg.iter().map(|(name, _)| name.as_str()).collect();
    names.dedup();
    for name in names.into_iter().filter(|name| *name != "debug_assertions") {
        let values: Vec<&str> = cfg
            .iter()
            .filter(|(each, _)| each == name)
            .filter_map(|(_, value)| value.as_deref())
            .collect();
        set(&format!("CARGO_CFG_{}", envify(name)), values.join(","));
    }
    for (name, directives, run) in links {
        for (key, value) in &directives.metadata {
            set(
                &format!("DEP_{}_{}", envify(name), envify(key)),
                value.clone(),
            );
        }
        tree.insert_folder(&run.path, run.folder.digest)?;
        lent.push(run.folder.clone());
    }
    let mut label = format!("run build script of {}", placed.package.name);
    match part {
        Part::Whole => {}
        Part::Shard { index, count } => {
            set("RIKKA_SHARD", format!("{index}/{count}"));
            label = format!("{label}, part {} of {count}", index + 1);
        }
        Part::Rest(made) => {
            set("RIKKA_SHARD", "done".to_owned());
            tree.insert_folder(&folder, made.digest)?;
            lent.push(made.clone());
        }
    }
    environment.extend(toolchain.environment());
    if placed.member {
        environment.extend(toolchain.generators());
    }

    let program = format!("{ROOT}/{}", program.path);
    Ok(Action {
        label,
        arguments: vec![
            toolchain.bash.clone(),
            "-c".to_owned(),
            format!(
                "mkdir -p \"$OUT_DIR\" && cd '{}' && exec {program}",
                placed.folder
            ),
        ],
        environment,
        inputs: tree,
        lent,
        outputs: vec![folder],
    })
}

pub(crate) fn run_tests(
    plan: &Plan,
    toolchain: &Toolchain,
    index: usize,
    program: &Artifact,
    programs: &[(String, Artifact)],
    arguments: &[String],
) -> Result<Action> {
    let unit = &plan.units[index];
    let placed = plan.placed(index);
    let mut tree = Tree::default();
    let mut lent = Vec::new();
    sources(unit, placed, &mut tree, &mut lent)?;
    tree.insert_file(&program.path, program.file)?;
    for (name, program) in programs {
        tree.insert_file(&format!("{PROGRAMS}/{name}"), program.file)?;
    }
    let mut environment = toolchain.test_environment();
    environment.extend(
        [("LANG", "C.UTF-8"), ("TZ", "UTC")]
            .map(|(name, value)| (name.to_owned(), value.to_owned())),
    );
    let mut command = vec![
        toolchain.bash.clone(),
        "-euc".to_owned(),
        SCRATCH.to_owned(),
        "test".to_owned(),
        format!("./{}", program.path),
    ];
    command.extend(arguments.iter().cloned());
    Ok(Action {
        label: format!("run {}", describe(unit, placed)),
        arguments: command,
        environment,
        inputs: tree,
        lent,
        outputs: Vec::new(),
    })
}

fn sources(
    unit: &Unit,
    placed: &Placed,
    tree: &mut Tree,
    lent: &mut Vec<Arc<Folder>>,
) -> Result<()> {
    let own = match (&placed.tests, unit.mode) {
        (Some(tests), Mode::Test) => tests,
        _ => &placed.code,
    };
    tree.insert_folder(&placed.folder, own.digest)?;
    lent.push(own.clone());
    for borrowed in &placed.borrowed {
        match &borrowed.node {
            Node::File(file, folder) => {
                tree.insert_file(&borrowed.path, *file)?;
                lent.push(folder.clone());
            }
            Node::Folder(folder) => {
                tree.insert_folder(&borrowed.path, folder.digest)?;
                lent.push(folder.clone());
            }
        }
    }
    Ok(())
}

fn source_path(unit: &Unit, placed: &Placed) -> Result<String> {
    let inside = unit
        .target
        .src_path
        .strip_prefix(placed.package.root()?)
        .with_context(|| {
            format!(
                "{} lies outside its package",
                unit.target.src_path.display()
            )
        })?;
    Ok(format!("{}/{}", placed.folder, inside.display()))
}

fn profile_flags(unit: &Unit, emit: Emit) -> Vec<String> {
    let profile = &unit.profile;
    let test = unit.mode == Mode::Test;
    let mut flags = Vec::new();
    let opt_level = match test {
        true if profile.lto == "false" => "0",
        _ => &profile.opt_level,
    };
    flags.push(format!("-Copt-level={opt_level}"));
    if let Some(level) = profile.debuginfo() {
        flags.push(format!("-Cdebuginfo={level}"));
    }
    if let Some(backend) = &profile.codegen_backend
        && backend != "llvm"
        && !test
    {
        flags.push(format!("-Zcodegen-backend={backend}"));
    }
    if let Some(units) = profile.codegen_units {
        flags.push(format!("-Ccodegen-units={units}"));
    }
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
    match profile.lto.as_str() {
        "false" | "off" => flags.push("-Cembed-bitcode=no".to_owned()),
        lto if emit == Emit::Linked && !is_host => flags.push(format!("-Clto={lto}")),
        _ => {}
    }
    if emit == Emit::Linked && profile.strip.level() != "none" {
        flags.push(format!("-Cstrip={}", profile.strip.level()));
    }
    flags
}

fn switch(on: bool) -> &'static str {
    match on {
        true => "on",
        false => "off",
    }
}

fn package_environment(placed: &Placed) -> Vec<(String, String)> {
    let Package {
        name,
        version,
        authors,
        description,
        homepage,
        repository,
        license,
        license_file,
        readme,
        rust_version,
        ..
    } = &placed.package;
    let (numbers, pre) = version
        .split_once('+')
        .map_or(version.as_str(), |(version, _)| version)
        .split_once('-')
        .unwrap_or((version.split('+').next().unwrap_or_default(), ""));
    let mut numbers = numbers.split('.');
    let mut number = || numbers.next().unwrap_or_default().to_owned();
    let text = |value: &Option<String>| value.clone().unwrap_or_default();
    [
        ("CARGO_MANIFEST_DIR", format!("{ROOT}/{}", placed.folder)),
        (
            "CARGO_MANIFEST_PATH",
            format!("{ROOT}/{}/Cargo.toml", placed.folder),
        ),
        ("CARGO_PKG_NAME", name.clone()),
        ("CARGO_PKG_VERSION", version.clone()),
        ("CARGO_PKG_VERSION_MAJOR", number()),
        ("CARGO_PKG_VERSION_MINOR", number()),
        ("CARGO_PKG_VERSION_PATCH", number()),
        ("CARGO_PKG_VERSION_PRE", pre.to_owned()),
        ("CARGO_PKG_AUTHORS", authors.join(":")),
        ("CARGO_PKG_DESCRIPTION", text(description)),
        ("CARGO_PKG_HOMEPAGE", text(homepage)),
        ("CARGO_PKG_REPOSITORY", text(repository)),
        ("CARGO_PKG_LICENSE", text(license)),
        ("CARGO_PKG_LICENSE_FILE", text(license_file)),
        ("CARGO_PKG_README", text(readme)),
        ("CARGO_PKG_RUST_VERSION", text(rust_version)),
    ]
    .map(|(name, value)| (name.to_owned(), value))
    .to_vec()
}

fn describe(unit: &Unit, placed: &Placed) -> String {
    match unit.mode {
        Mode::Test => format!("{} (test {})", placed.package.name, unit.target.name),
        _ if unit.target.is("custom-build") => format!("{} (build script)", placed.package.name),
        _ => placed.package.name.clone(),
    }
}

fn envify(name: &str) -> String {
    name.chars()
        .flat_map(char::to_uppercase)
        .map(|letter| match letter {
            '-' => '_',
            letter => letter,
        })
        .collect()
}
