use std::sync::Arc;

use anyhow::Result;

use super::rustc::{Artifact, ScriptRun, package_environment, script_folder};
use super::{Action, ROOT, owned};
use crate::plan::Plan;
use crate::toolchain::{Image, LINUX, Toolchain};
use crate::tree::{File, Folder};

const CPUS: usize = 3;
const VERSION: &str = "RIKKA_VERSION";
const SHARD: &str = "RIKKA_SHARD";
const SHARDS_DONE: &str = "done";

const BINDINGS: [&str; 2] = ["libspa-sys", "pipewire-sys"];
const SILENCED: [&str; 1] = ["blenderui-sys"];
const ARCHIVES: &str = "archives";

pub(crate) type Cfg = Vec<(String, Option<String>)>;

#[derive(Clone, Debug)]
pub(crate) enum Part {
    Whole,
    Shard { index: usize, count: usize },
    Rest(Arc<Folder>),
}

#[derive(Clone, Copy, Debug)]
pub(crate) struct Script<'a> {
    pub(crate) index: usize,
    pub(crate) program: &'a Artifact,
    pub(crate) links: &'a [(String, ScriptRun)],
    pub(crate) archives: &'a [(String, Arc<Folder>)],
}

pub(crate) fn replacement(plan: &Plan, toolchain: &Toolchain, index: usize) -> Option<Action> {
    let name = plan.placed(index).name.as_str();
    if BINDINGS.contains(&name) {
        return Some(copy_bindings(plan, toolchain, index));
    }
    SILENCED.contains(&name).then(|| {
        let folder = script_folder(plan, index);
        let mut action = Action::new(
            format!("replace {name}'s build script"),
            vec![
                toolchain.bash.clone(),
                "-c".to_owned(),
                format!("mkdir -p {folder} && : >{}", directives_file(&folder)),
            ],
        );
        action.environment = owned([("PATH", &toolchain.path)]);
        action.outputs = script_outputs(folder);
        action
    })
}

pub(crate) fn directives_file(folder: &str) -> String {
    format!("{folder}.directives")
}

fn script_outputs(folder: String) -> Vec<String> {
    vec![directives_file(&folder), folder]
}

pub(crate) fn unpack(toolchain: &Toolchain, name: &str, archive: File) -> Result<Action> {
    let folder = format!("{ARCHIVES}/{name}");
    let mut action = Action::new(
        format!("unpack {name}"),
        vec![
            toolchain.bash.clone(),
            "-c".to_owned(),
            format!(
                "mkdir -p {folder} && tar --extract --file archive --directory {folder} --strip-components 1"
            ),
        ],
    );
    action.inputs.insert_file("archive", archive)?;
    action.environment = owned([("PATH", &toolchain.path)]);
    action.outputs = vec![folder];
    Ok(action)
}

pub(crate) fn run(
    plan: &Plan,
    toolchain: &Toolchain,
    cfg: &Cfg,
    script: Script<'_>,
    part: &Part,
) -> Result<Action> {
    let Script {
        index,
        program,
        links,
        archives,
    } = script;
    let unit = &plan.units[index];
    let placed = plan.placed(index);
    let package = plan.package(index);
    let folder = script_folder(plan, index);
    let for_windows = plan.is_for_windows(index);

    let start = format!(
        "mkdir -p \"$OUT_DIR\" && cd '{}' && exec {ROOT}/{} >{ROOT}/{}",
        placed.folder,
        program.path,
        directives_file(&folder)
    );
    let mut action = Action::new(
        format!("run {}'s build script", placed.name),
        vec![toolchain.bash.clone(), "-c".to_owned(), start],
    );
    action.add_code(placed)?;
    action.inputs.insert_file(&program.path, program.file)?;
    action.outputs = script_outputs(folder.clone());
    action.cpus = CPUS;

    let mut environment = package_environment(placed, package);
    let mut set = |name: &str, value: String| environment.push((name.to_owned(), value));
    set("OUT_DIR", format!("{ROOT}/{folder}"));
    set(
        "TARGET",
        unit.platform.clone().unwrap_or_else(|| LINUX.to_owned()),
    );
    set("HOST", LINUX.to_owned());
    set("NUM_JOBS", CPUS.to_string());
    set("OPT_LEVEL", unit.profile.opt_level.clone());
    set("DEBUG", unit.profile.debuginfo().is_some().to_string());
    set(
        "PROFILE",
        match plan.variant.release {
            true => "release",
            false => "debug",
        }
        .to_owned(),
    );
    set("RUSTC", toolchain.program_text("rustc"));
    set("RUSTDOC", toolchain.program_text("rustdoc"));
    set("CARGO_ENCODED_RUSTFLAGS", String::new());
    set("SOURCE_DATE_EPOCH", "0".to_owned());
    set("VERGEN_IDEMPOTENT", "1".to_owned());
    if let Some(links) = &package.links {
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
    for (name, run) in links {
        for (key, value) in &run.directives.metadata {
            set(
                &format!("DEP_{}_{}", envify(name), envify(key)),
                value.clone(),
            );
        }
        action.lend(&run.path, &run.folder)?;
    }
    for (name, folder) in archives {
        let path = format!("{ARCHIVES}/{name}");
        set(
            &format!("RIKKA_ARCHIVE_{}", envify(name)),
            format!("{ROOT}/{path}"),
        );
        action.lend(&path, folder)?;
    }
    match part {
        Part::Whole => {}
        Part::Shard { index, count } => {
            set(SHARD, format!("{index}/{count}"));
            action.label = format!("{}, part {} of {count}", action.label, index + 1);
        }
        Part::Rest(made) => {
            set(SHARD, SHARDS_DONE.to_owned());
            action.lend(&folder, made)?;
        }
    }
    if placed.member {
        environment.extend(toolchain.generators());
        if let Some(version) = &plan.variant.version {
            environment.push((VERSION.to_owned(), version.clone()));
        }
    }
    match for_windows {
        true => {
            environment.extend(toolchain.windows_environment());
            action.image = Image::Cross;
        }
        false => environment.extend(toolchain.script_environment()),
    }
    action.environment = environment;
    Ok(action)
}

fn copy_bindings(plan: &Plan, toolchain: &Toolchain, index: usize) -> Action {
    let folder = script_folder(plan, index);
    let directives = directives_file(&folder);
    let name = &plan.placed(index).name;
    let script = format!(
        "mkdir -p {folder}\n\
         exec >{directives}\n\
         cp --no-preserve=mode \"$RIKKA_RUST_BINDINGS\"/{name}/* {folder}/\n\
         echo cargo::rustc-link-search=native={ROOT}/{folder}\n\
         while read -r library; do echo \"cargo::rustc-link-lib=$library\"; done <{folder}/links"
    );
    let mut action = Action::new(
        format!("copy {name}'s bindings"),
        vec![toolchain.bash.clone(), "-euc".to_owned(), script],
    );
    action.environment = owned([("PATH", &toolchain.path)]);
    action.environment.push(toolchain.bindings());
    action.outputs = script_outputs(folder);
    action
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
