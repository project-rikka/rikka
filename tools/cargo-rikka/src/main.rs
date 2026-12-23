use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::time::{Duration, Instant};

use anyhow::{Context, Result, bail};
use clap::{Args, Parser, Subcommand};

use crate::action::Origin;
use crate::cargo::Cargo;
use crate::engine::{Built, Engine};
use crate::memory::Memory;
use crate::plan::Plan;
use crate::remote::Remote;
use crate::toolchain::Toolchain;

mod action;
mod cargo;
mod engine;
mod memory;
mod plan;
mod protocol;
mod remote;
mod rustc;
mod script;
mod toolchain;
mod tree;

const SLOWEST: usize = 12;

#[derive(Parser)]
#[command(bin_name = "cargo rikka", about = "Builds and tests the workspace")]
struct Arguments {
    #[arg(long, env = "RIKKA_TOOLCHAIN", hide = true)]
    toolchain: PathBuf,
    #[arg(long, env = "BUILDBUDDY_API_KEY", hide = true, hide_env_values = true)]
    key: String,
    #[arg(long, help = "list the slowest steps")]
    timings: bool,
    #[command(subcommand)]
    command: Task,
}

#[derive(Subcommand)]
enum Task {
    #[command(about = "compile packages")]
    Build(Selection),
    #[command(about = "run the tests of packages")]
    Test {
        #[command(flatten)]
        selection: Selection,
        #[arg(long, help = "compile the tests without running them")]
        no_run: bool,
        #[arg(
            last = true,
            help = "arguments for the test programs, such as a test's name"
        )]
        arguments: Vec<String>,
    },
}

#[derive(Args)]
struct Selection {
    #[arg(short, long = "package")]
    packages: Vec<String>,
    #[arg(long)]
    release: bool,
    #[arg(long, help = "fetch what was built into this folder")]
    out: Option<PathBuf>,
}

impl Task {
    fn selection(&self) -> &Selection {
        let (Self::Build(selection) | Self::Test { selection, .. }) = self;
        selection
    }

    fn tests(&self) -> Option<&[String]> {
        match self {
            Self::Test {
                no_run: false,
                arguments,
                ..
            } => Some(arguments),
            Self::Test { .. } | Self::Build(_) => None,
        }
    }

    fn planned(&self) -> Vec<&str> {
        let selection = self.selection();
        let mut command = match self {
            Self::Build(_) => vec!["build"],
            Self::Test { .. } => vec!["test", "--no-run", "--tests"],
        };
        for package in &selection.packages {
            command.extend(["-p", package]);
        }
        if selection.packages.is_empty() {
            command.push("--workspace");
        }
        if selection.release {
            command.push("--release");
        }
        command
    }
}

fn main() -> ExitCode {
    let mut words: Vec<std::ffi::OsString> = std::env::args_os().collect();
    if words.get(1).is_some_and(|word| word == "rikka") {
        words.remove(1);
    }
    match run(&Arguments::parse_from(words)) {
        Ok(true) => ExitCode::SUCCESS,
        Ok(false) => ExitCode::FAILURE,
        Err(error) => {
            eprintln!("error: {error:#}");
            ExitCode::FAILURE
        }
    }
}

#[tokio::main]
async fn run(arguments: &Arguments) -> Result<bool> {
    let begun = Instant::now();
    let workspace = workspace()?;
    let toolchain = Toolchain::read(&arguments.toolchain)?;
    let cargo = Cargo {
        toolchain: &toolchain,
        workspace: &workspace,
    };
    let planned = arguments.command.planned();
    let (metadata, graph) = std::thread::scope(|scope| {
        let metadata = scope.spawn(|| cargo.metadata());
        let graph = cargo.unit_graph(&planned);
        (metadata.join().expect("asking cargo does not panic"), graph)
    });
    let asked = begun.elapsed();
    let plan = Plan::new(metadata?, graph?, &toolchain)?;
    let read = begun.elapsed();
    let lints = cargo::lint_flags(&workspace)?;
    let memory = Memory::open(&state_folder()?)?;
    let remote = Remote::connect(&arguments.key, &toolchain.image, memory)?;
    let engine = Engine::new(plan, toolchain, lints, remote)?;
    let built = engine.build(arguments.command.tests()).await?;
    if let Some(out) = &arguments.command.selection().out {
        fetch(&engine, &built, out).await?;
    }
    report(&engine, &built, arguments.timings, begun, asked, read);
    Ok(built.artifacts.iter().all(|(_, result)| result.is_ok()))
}

fn workspace() -> Result<PathBuf> {
    let here = std::env::current_dir().context("failed to find the current folder")?;
    here.ancestors()
        .filter(|folder| folder.join("Cargo.lock").exists())
        .last()
        .map(Path::to_owned)
        .context("no Cargo workspace holds the current folder")
}

fn state_folder() -> Result<PathBuf> {
    let cache = match std::env::var_os("XDG_CACHE_HOME") {
        Some(cache) => PathBuf::from(cache),
        None => PathBuf::from(std::env::var_os("HOME").context("HOME is not set")?).join(".cache"),
    };
    Ok(cache.join("cargo-rikka"))
}

async fn fetch(engine: &Engine, built: &Built, out: &Path) -> Result<()> {
    std::fs::create_dir_all(out).with_context(|| format!("failed to create {}", out.display()))?;
    for (unit, result) in &built.artifacts {
        let Ok(artifact) = result else {
            bail!("nothing was fetched because the build failed");
        };
        let name = &engine.plan().units[*unit].target.name;
        engine
            .remote()
            .download(&artifact.file, &out.join(name))
            .await?;
    }
    Ok(())
}

fn report(
    engine: &Engine,
    built: &Built,
    timings: bool,
    begun: Instant,
    asked: Duration,
    read: Duration,
) {
    let total = begun.elapsed();
    if timings {
        let mut slowest: Vec<_> = built.steps.iter().collect();
        slowest.sort_by_key(|step| std::cmp::Reverse(step.ended - step.started));
        for step in slowest.into_iter().take(SLOWEST) {
            let worked = match step.origin {
                Origin::Executed(took) => format!("{:.2}s on the worker", took.as_secs_f64()),
                Origin::Cached => "cached".to_owned(),
                Origin::Remembered => "remembered".to_owned(),
            };
            eprintln!(
                "{:7.2}s from {:7.2}s  {} ({worked})",
                (step.ended - step.started).as_secs_f64(),
                step.started.as_secs_f64(),
                step.label
            );
        }
        eprintln!(
            "cargo planned in {:.2}s, sources read in {:.2}s",
            asked.as_secs_f64(),
            (read - asked).as_secs_f64()
        );
    }
    let count = |wanted: fn(&Origin) -> bool| {
        built
            .steps
            .iter()
            .filter(|step| wanted(&step.origin))
            .count()
    };
    let failures = built
        .artifacts
        .iter()
        .filter(|(_, result)| result.is_err())
        .count();
    let (sent, received) = engine.remote().traffic();
    eprintln!(
        "{} in {:.2}s: {} executed, {} cached, {} unchanged; sent {:.1} MB, received {:.1} MB",
        match failures {
            0 => "finished".to_owned(),
            failures => format!("{failures} targets failed"),
        },
        total.as_secs_f64(),
        count(|origin| matches!(origin, Origin::Executed(_))),
        count(|origin| *origin == Origin::Cached),
        count(|origin| *origin == Origin::Remembered),
        sent as f64 / 1e6,
        received as f64 / 1e6,
    );
}
