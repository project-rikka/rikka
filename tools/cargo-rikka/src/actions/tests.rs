use std::sync::Arc;
use std::time::Duration;

use anyhow::{Context, Result};

use super::rustc::{Artifact, describe, package_environment};
use super::{Action, Devices, PROGRAMS, owned};
use crate::plan::{DeclaredTest, HRTF, Plan};
use crate::toolchain::{Image, Toolchain};
use crate::tree::{Digest, File, Folder};

const RUNNER: &str = include_str!("tests.sh");
const JOBS: usize = 4;
const RASTERIZER_THREADS: usize = 2;
const GRAPHICS_MEMORY: &str = "16GB";
const RESULTS: &str = "results";
const PASSED: &str = "passed";
const RESULT: &str = "result";
const ENGINE: &str = "engine/chromium/launcher";
const TIMED_OUT: i32 = 124;
const PROPERTY_VARIABLES: [&str; 2] = ["RIKKA_PROPERTY_REPLAY", "RIKKA_PROPERTY_SECONDS"];

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Outcome {
    pub name: String,
    pub status: i32,
    pub took: Duration,
    pub log: usize,
}

impl Outcome {
    pub fn parse(output: &str) -> Result<Vec<Self>> {
        output
            .lines()
            .filter_map(|line| line.strip_prefix(RESULT)?.strip_prefix('\t'))
            .map(|line| {
                let mut words = line.splitn(4, '\t');
                let mut word = || words.next().context("a test's result is cut short");
                Ok(Self {
                    status: word()?.parse()?,
                    took: Duration::from_micros(word()?.parse()?),
                    log: word()?.parse()?,
                    name: word()?.to_owned(),
                })
            })
            .collect()
    }

    pub fn passed(&self) -> bool {
        self.status == 0
    }

    pub fn timed_out(&self) -> bool {
        self.status == TIMED_OUT
    }
}

#[derive(Clone, Debug)]
pub(crate) struct Suite {
    pub(crate) index: usize,
    pub(crate) shard: usize,
    pub(crate) arguments: Vec<String>,
    pub(crate) system_gpu: bool,
}

pub(crate) fn shards(declared: &DeclaredTest, arguments: &[String]) -> usize {
    match arguments.is_empty() {
        true => declared.shards.max(1),
        false => 1,
    }
}

pub(crate) fn run(
    plan: &Plan,
    toolchain: &Toolchain,
    suite: &Suite,
    program: &Artifact,
    programs: &[(String, Artifact)],
    engine: Option<&Arc<Folder>>,
    passed: &[String],
) -> Result<Action> {
    let unit = &plan.units[suite.index];
    let placed = plan.placed(suite.index);
    let declared = plan.declared_test(suite.index);
    let shards = shards(&declared, &suite.arguments);
    let graphics = declared.gpu || declared.chromium;
    let jobs = match declared.shared {
        true => 1,
        false => JOBS,
    };

    let mut arguments = vec![
        toolchain.bash.clone(),
        "-c".to_owned(),
        RUNNER.to_owned(),
        "tests".to_owned(),
        program.path.clone(),
        declared.limit.to_string(),
        jobs.to_string(),
        suite.shard.to_string(),
        shards.to_string(),
        match declared.shared {
            true => "shared",
            false => "alone",
        }
        .to_owned(),
    ];
    arguments.extend(suite.arguments.iter().cloned());
    let mut label = format!("test {}", describe(unit, placed));
    if shards > 1 {
        label = format!("{label}, part {} of {shards}", suite.shard + 1);
    }
    let mut action = Action::new(label, arguments);
    action.lend(
        &placed.folder,
        placed.tests.as_ref().unwrap_or(&placed.code),
    )?;
    action.borrow(&placed.borrowed)?;
    if let Some(borrowed) = placed.borrowed_by_test.get(&unit.target.name) {
        action.borrow(borrowed)?;
    }
    action.inputs.insert_file(&program.path, program.file)?;
    for (name, program) in programs {
        action
            .inputs
            .insert_file(&format!("{PROGRAMS}/{name}"), program.file)?;
    }
    if !passed.is_empty() {
        let listed = passed.join("\n") + "\n";
        let file = File::plain(Digest::of(listed.as_bytes()));
        action.add_file(PASSED, file, listed.into_bytes())?;
    }

    action.environment = package_environment(placed, plan.package(suite.index));
    action.environment.extend(toolchain.test_environment());
    for name in PROPERTY_VARIABLES {
        if let Ok(value) = std::env::var(name) {
            action.environment.push((name.to_owned(), value));
        }
    }
    action
        .environment
        .extend(owned([("PACKAGE_FOLDER", &placed.folder)]));
    if let Some(hrtf) = plan.hrtf.as_ref().filter(|_| declared.hrtf) {
        action.lend(HRTF, hrtf)?;
        action
            .environment
            .retain(|(name, _)| name != "RIKKA_HRTF_PATH");
        action
            .environment
            .extend(owned([("RIKKA_HRTF_PATH", &super::inside(HRTF))]));
    }
    if let Some(engine) = engine {
        action.lend(ENGINE, engine)?;
        action
            .environment
            .extend(owned([("RIKKA_CHROMIUM_PATH", &super::inside(ENGINE))]));
    }
    if suite.system_gpu && declared.gpu {
        action.devices = Devices::System;
    } else if graphics {
        action.environment.extend(toolchain.software_rendering());
    }
    if graphics {
        action.image = Image::Graphics;
        action.memory = Some(GRAPHICS_MEMORY);
    }
    action.cpus = jobs * if graphics { RASTERIZER_THREADS } else { 1 };
    action.outputs = vec![RESULTS.to_owned()];
    Ok(action)
}
