use std::path::{Path, PathBuf};

use anyhow::{Context, Result};
use clap::{ArgGroup, Args, Parser, Subcommand};

use crate::builder::Profile;
use crate::release::{Bump, Share, Stage, Version};

mod bodies;
mod builder;
mod chromium;
mod components;
mod dist;
mod environment;
mod ffmpeg_layout;
mod grammars;
mod host;
mod ltc;
mod monkey;
mod nix;
mod public_suffix;
mod release;
mod run;
mod shipped;
mod tree;
mod unicode;
mod web;

const SETTINGS: &str = "nix/dist/settings.json";

const PALETTES: &str = "crates/graphics/rikka-theme/palettes.json";

#[derive(Parser)]
#[command(
    bin_name = "cargo xtask",
    about = "Rikka workspace tasks",
    arg_required_else_help = true
)]
struct Xtask {
    #[command(subcommand)]
    task: Task,
}

#[derive(Subcommand)]
enum Task {
    #[command(
        subcommand,
        about = "build portable components for a local distribution"
    )]
    Dist(DistTask),
    #[command(
        about = "release a new version of the tip of main on GitHub Actions: push its packages \
                 to the rikka Cachix cache, commit and tag it on main and publish its Windows \
                 ZIPs and the RikkaOS ISO as a GitHub release (needs gh signed in with write \
                 access to project-rikka/rikka)"
    )]
    Release {
        #[command(flatten)]
        bump: BumpArgs,
        #[arg(
            long,
            help = "build and check everything, but push, pin and publish nothing"
        )]
        dry_run: bool,
    },
    #[command(hide = true, about = "run one stage of the release workflow")]
    ReleaseStage {
        stage: Stage,
        #[arg(long, help = "patch, minor, major or MAJOR.MINOR.PATCH")]
        bump: Option<Bump>,
        #[arg(
            long,
            help = "which part of the programs this job compiles, as INDEX/COUNT"
        )]
        share: Option<Share>,
        #[arg(long, help = "folder the stages hand their files over in")]
        work: PathBuf,
        #[arg(long, help = "push, pin and publish nothing")]
        dry_run: bool,
    },
    #[command(
        about = "build the session into a tree of its own and start its compositor in a window \
                 of this session"
    )]
    Compositor {
        #[command(flatten)]
        build: DevBuild,
        #[arg(last = true, help = "arguments for the compositor")]
        arguments: Vec<String>,
    },
    #[command(
        about = "run the RikkaOS installer as the live medium shows it: a simple session in a \
                 window with the theme wallpaper and the installer on a made-up machine"
    )]
    Installer {
        #[command(flatten)]
        build: DevBuild,
    },
    #[command(about = "build one application and run it as a separate dev instance")]
    App {
        application: String,
        #[command(flatten)]
        build: DevBuild,
        #[arg(
            long,
            conflicts_with = "release",
            help = "build with the system allocator and line tables, ready for a heap profiler to \
                    attach"
        )]
        heap_profile: bool,
        #[arg(last = true, help = "arguments for the application")]
        arguments: Vec<String>,
    },
    #[command(
        about = "press random keys and buttons in one program, or in the whole desktop when none \
                 is named, inside a sandbox without this machine's session, home or network, and \
                 report every end that is no clean exit"
    )]
    Monkey {
        program: Option<String>,
        #[command(flatten)]
        build: DevBuild,
        #[command(flatten)]
        play: monkey::Play,
        #[arg(
            long = "open",
            value_name = "FILE",
            requires = "program",
            help = "file whose copy the program opens; may be repeated"
        )]
        documents: Vec<PathBuf>,
    },
    #[command(hide = true, about = "play inside the sandbox that `monkey` made")]
    MonkeySession {
        program: Option<String>,
        #[command(flatten)]
        play: monkey::Play,
    },
    #[command(about = "regenerate the emoji list and its localized names")]
    EmojiData,
    #[command(about = "regenerate rikka-video's FFmpeg ABI layout assertions")]
    FfmpegLayout,
    #[command(about = "refit rikka-ltc's GGX area-light tables")]
    Ltc,
    #[command(
        about = "regenerate the committed settings catalog from the crates that own each domain"
    )]
    Settings,
    #[command(
        about = "regenerate the committed resolved palettes of the built-in themes the websites read"
    )]
    Themes,
    #[command(
        about = "regenerate the highlighting queries of the grammars nix/packages/grammars.json pins"
    )]
    GrammarQueries,
    #[command(about = "remake the bodies Modeler starts figures from out of VRoid's CC0 samples")]
    ModelerBodies,
    #[command(about = "refresh the committed public suffix list and its test vectors")]
    PublicSuffix,
}

#[derive(Subcommand)]
enum DistTask {
    #[command(
        about = "build components portably, add them to the Nix store and write their release \
                 entries"
    )]
    Build {
        #[arg(required = true)]
        components: Vec<String>,
        #[arg(long, help = "the components' version, MAJOR.MINOR.PATCH")]
        version: String,
        #[arg(long, help = "folder that receives the entries and the store roots")]
        out: PathBuf,
    },
    #[command(about = "merge built components into a checkout's nix/dist/release.json")]
    Publish {
        #[arg(long, help = "folder holding the built components' entries")]
        entries: PathBuf,
        #[arg(long, help = "checkout of this repository to update")]
        into: PathBuf,
    },
    #[command(about = "build the portable Windows ZIP of every application that runs on Windows")]
    Windows {
        #[arg(
            long,
            help = "the version written into the programs, MAJOR.MINOR.PATCH"
        )]
        version: String,
        #[arg(long, help = "folder that receives the archives")]
        out: PathBuf,
    },
}

#[derive(Args)]
#[command(group(ArgGroup::new("bump").required(true).multiple(false)))]
struct BumpArgs {
    #[arg(long, group = "bump", help = "raise the patch version")]
    patch: bool,
    #[arg(long, group = "bump", help = "raise the minor version")]
    minor: bool,
    #[arg(long, group = "bump", help = "raise the major version")]
    major: bool,
    #[arg(long, group = "bump", help = "publish exactly this MAJOR.MINOR.PATCH")]
    version: Option<String>,
}

impl BumpArgs {
    fn bump(&self) -> Result<Bump> {
        Ok(match &self.version {
            Some(version) => Bump::Exact(Version::parse(version)?),
            None if self.major => Bump::Major,
            None if self.minor => Bump::Minor,
            None => Bump::Patch,
        })
    }
}

#[derive(Args)]
struct DevBuild {
    #[arg(
        long,
        help = "build with release optimizations instead of the development configuration"
    )]
    release: bool,
}

impl DevBuild {
    fn profile(&self) -> Profile {
        match self.release {
            true => Profile::Release,
            false => Profile::Dev,
        }
    }
}

fn invoked_at(path: &Path) -> Result<PathBuf> {
    std::path::absolute(path).with_context(|| format!("failed to resolve {}", path.display()))
}

fn main() -> Result<()> {
    let task = Xtask::parse().task;
    let workspace = builder::workspace()?;
    match task {
        Task::Dist(DistTask::Build {
            components,
            version,
            out,
        }) => {
            let components = components
                .iter()
                .map(|id| dist::find(id))
                .collect::<Result<Vec<_>>>()?;
            let version = Version::parse(&version)?;
            let out = invoked_at(&out)?;
            let built = dist::compile(&workspace, Profile::Dist, &components, version)?;
            dist::build(&workspace, &built, &components, version, &out).map(drop)
        }
        Task::Dist(DistTask::Publish { entries, into }) => {
            dist::publish(&invoked_at(&entries)?, &invoked_at(&into)?)
        }
        Task::Dist(DistTask::Windows { version, out }) => {
            let components: Vec<_> = dist::windows_components().collect();
            let version = Version::parse(&version)?;
            let built = dist::compile(&workspace, Profile::Windows, &components, version)?;
            dist::windows(&workspace, &built, version, &invoked_at(&out)?).map(drop)
        }
        Task::Release { bump, dry_run } => release::release(&workspace, &bump.bump()?, dry_run),
        Task::ReleaseStage {
            stage,
            bump,
            share,
            work,
            dry_run,
        } => release::stage(
            &workspace,
            stage,
            bump.as_ref(),
            share,
            &invoked_at(&work)?,
            dry_run,
        ),
        Task::Compositor { build, arguments } => {
            run::compositor(&workspace, build.profile(), &arguments)
        }
        Task::Installer { build } => run::installer(&workspace, build.profile()),
        Task::App {
            application,
            build,
            heap_profile,
            arguments,
        } => {
            let profile = match heap_profile {
                true => Profile::Heap,
                false => build.profile(),
            };
            run::app(&workspace, &application, profile, &arguments)
        }
        Task::Monkey {
            program,
            build,
            play,
            documents,
        } => {
            let documents = documents
                .iter()
                .map(|document| invoked_at(document))
                .collect::<Result<Vec<_>>>()?;
            monkey::sandboxed(
                &workspace,
                build.profile(),
                program.as_deref(),
                &play,
                &documents,
            )
        }
        Task::MonkeySession { program, play } => monkey::session(program.as_deref(), &play),
        Task::EmojiData => unicode::emoji(&workspace),
        Task::FfmpegLayout => ffmpeg_layout::run(&workspace),
        Task::Ltc => ltc::run(&workspace),
        Task::Settings => {
            builder::run(&workspace, "settings-catalog", &[&workspace.join(SETTINGS)])
        }
        Task::Themes => builder::run(
            &workspace,
            "rikka-theme-palettes",
            &[&workspace.join(PALETTES)],
        ),
        Task::GrammarQueries => grammars::queries(&workspace),
        Task::ModelerBodies => bodies::run(&workspace),
        Task::PublicSuffix => public_suffix::refresh(&workspace),
    }
}
