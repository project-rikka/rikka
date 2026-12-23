use std::ffi::OsString;
use std::path::PathBuf;
use std::process::ExitCode;

use anyhow::Result;
use clap::{ArgAction, Args, Parser, Subcommand};

use crate::commands::{self, Checkout, Workshop};
use crate::plan::{Platform, Variant};
use crate::toolchain::Linkage;

#[derive(Debug, Parser)]
#[command(
    name = "cargo-rikka",
    bin_name = "cargo rikka",
    about = "Builds, checks and tests Rikka: here, or on BuildBuddy when rikka-build.toml turns it on"
)]
struct Arguments {
    #[arg(
        long,
        env = "RIKKA_TOOLCHAIN",
        global = true,
        hide = true,
        help = "the Nix toolchain's description"
    )]
    toolchain: Option<PathBuf>,
    #[arg(long, global = true, help = "list the slowest steps")]
    timings: bool,
    #[command(subcommand)]
    task: Task,
}

#[derive(Debug, Subcommand)]
enum Task {
    #[command(flatten)]
    Shop(ShopTask),
    #[command(about = "format the Rust sources")]
    Fmt {
        #[arg(long, help = "only list the files that need formatting")]
        check: bool,
    },
    #[command(about = "remove cached results and files that no recent build used")]
    Clean {
        #[arg(long, help = "remove everything, shared by every worktree")]
        all: bool,
    },
}

#[derive(Debug, Subcommand)]
enum ShopTask {
    #[command(about = "compile libraries and programs", visible_alias = "b")]
    Build {
        #[command(flatten)]
        packages: Packages,
        #[command(flatten)]
        variant: VariantArguments,
        #[arg(
            long = "program",
            value_name = "PROGRAM",
            conflicts_with = "packages",
            help = "only this program (repeatable)"
        )]
        programs: Vec<String>,
        #[arg(
            long,
            help = "put the programs into this folder, and programs.json naming what each reaches"
        )]
        out: Option<PathBuf>,
    },
    #[command(
        about = "check format, lints, layers and unused dependencies without linking",
        visible_alias = "c"
    )]
    Check {
        #[command(flatten)]
        packages: Packages,
        #[command(flatten)]
        variant: VariantArguments,
    },
    #[command(
        about = "run tests, reusing every result whose inputs are unchanged",
        visible_alias = "t"
    )]
    Test {
        #[command(flatten)]
        packages: Packages,
        #[arg(long, help = "also run the heavy suites")]
        large: bool,
        #[arg(long, help = "compile the tests without running them")]
        no_run: bool,
        #[arg(long, help = "show the output of tests that pass")]
        show_output: bool,
        #[arg(
            long,
            help = "run GPU suites on this machine's GPU instead of the software renderer (local builds)"
        )]
        system_gpu: bool,
        #[arg(long, help = "write a JUnit report")]
        junit: Option<PathBuf>,
        #[arg(
            long,
            value_delimiter = ',',
            help = "features to turn on, as PACKAGE/FEATURE"
        )]
        features: Vec<String>,
        #[arg(help = "run only the tests whose name contains this")]
        name: Option<String>,
        #[arg(last = true, help = "arguments for the test programs")]
        arguments: Vec<String>,
    },
    #[command(about = "build a program and run it here", visible_alias = "r")]
    Run {
        #[arg(help = "the program's name")]
        program: String,
        #[command(flatten)]
        variant: VariantArguments,
        #[arg(last = true, help = "arguments for the program")]
        arguments: Vec<OsString>,
    },
    #[command(about = "build the documentation of public libraries, refusing warnings")]
    Doc {
        #[command(flatten)]
        packages: Packages,
    },
    #[command(
        about = "put the Chromium engine's development launcher into a folder",
        hide = true
    )]
    Engine { out: PathBuf },
    #[command(
        about = "compare every planned compilation with the one Cargo itself would run",
        hide = true
    )]
    Conform,
}

#[derive(Debug, Args)]
struct Packages {
    #[arg(
        short,
        long = "package",
        value_name = "PACKAGE",
        action = ArgAction::Append,
        help = "only this package (repeatable); every package when none is named"
    )]
    packages: Vec<String>,
}

#[derive(Debug, Default, Args)]
struct VariantArguments {
    #[arg(long, help = "optimize as releases are")]
    release: bool,
    #[arg(
        long,
        help = "link for any system instead of this Nix store",
        requires = "release"
    )]
    portable: bool,
    #[arg(long, help = "build for Windows")]
    windows: bool,
    #[arg(long, help = "the release's version, MAJOR.MINOR.PATCH")]
    version_name: Option<String>,
    #[arg(
        long,
        value_delimiter = ',',
        help = "features to turn on, as PACKAGE/FEATURE"
    )]
    features: Vec<String>,
}

impl VariantArguments {
    fn variant(&self) -> Variant {
        Variant {
            release: self.release,
            linkage: match self.portable {
                true => Linkage::Portable,
                false => Linkage::Session,
            },
            platform: match self.windows {
                true => Platform::Windows,
                false => Platform::Linux,
            },
            version: self.version_name.clone(),
            features: self.features.clone(),
        }
    }
}

pub fn main() -> ExitCode {
    if commands::is_stand_in() {
        return commands::stand_in();
    }
    let mut words: Vec<OsString> = std::env::args_os().collect();
    if words.get(1).is_some_and(|word| word == "rikka") {
        words.remove(1);
    }
    match run(Arguments::parse_from(words)) {
        Ok(true) => ExitCode::SUCCESS,
        Ok(false) => ExitCode::FAILURE,
        Err(error) => {
            eprintln!("error: {error:#}");
            ExitCode::FAILURE
        }
    }
}

#[tokio::main]
async fn run(arguments: Arguments) -> Result<bool> {
    let checkout = Checkout::find(arguments.toolchain.as_deref())?;
    let task = match arguments.task {
        Task::Fmt { check } => return commands::format(&checkout, check),
        Task::Clean { all } => return commands::clean(&checkout, all),
        Task::Shop(task) => task,
    };
    let shop = Workshop::open(checkout, arguments.timings)?;
    match task {
        ShopTask::Build {
            packages,
            variant,
            programs,
            out,
        } => {
            commands::build(
                &shop,
                &packages.packages,
                &programs,
                variant.variant(),
                out.as_deref(),
            )
            .await
        }
        ShopTask::Check { packages, variant } => {
            commands::check(&shop, &packages.packages, variant.variant()).await
        }
        ShopTask::Test {
            packages,
            large,
            no_run,
            show_output,
            system_gpu,
            junit,
            features,
            name,
            arguments,
        } => {
            commands::test(
                &shop,
                &packages.packages,
                commands::Tests {
                    large,
                    no_run,
                    show_output,
                    system_gpu,
                    junit,
                    features,
                    arguments: name.into_iter().chain(arguments).collect(),
                },
            )
            .await
        }
        ShopTask::Run {
            program,
            variant,
            arguments,
        } => commands::run(&shop, &program, variant.variant(), &arguments).await,
        ShopTask::Doc { packages } => commands::document(&shop, &packages.packages).await,
        ShopTask::Engine { out } => commands::engine(&shop, &out).await,
        ShopTask::Conform => commands::conform(&shop),
    }
}
