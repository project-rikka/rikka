use std::path::PathBuf;

use anyhow::Result;
use clap::{ArgGroup, Args, Parser, Subcommand};

use crate::bazel::Profile;
use crate::release::{Bump, Stage, Version};

mod bazel;
mod committed;
mod components;
mod dist;
mod environment;
mod ffmpeg_layout;
mod gecko;
mod host;
mod ltc;
mod minecraft;
mod mirror;
mod nix;
mod public_suffix;
mod release;
mod run;
mod sdk;
mod settings;
mod shipped;
mod themes;
mod tree;
mod unicode;
mod web;

#[derive(Parser)]
#[command(
    bin_name = "bazel run //xtask --",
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
                 ZIPs, Rikka Client and the RikkaOS ISO as a GitHub release (needs gh signed in \
                 with write access to project-rikka/rikka)"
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
        #[arg(long, help = "folder the stages hand their files over in")]
        work: PathBuf,
        #[arg(long, help = "push, pin and publish nothing")]
        dry_run: bool,
    },
    #[command(
        about = "edit the Gecko engine's patches in a Firefox tree and follow Firefox releases"
    )]
    Gecko(GeckoArgs),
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
    #[command(about = "regenerate the emoji list and its localized names")]
    EmojiData,
    #[command(about = "regenerate rikka-video's FFmpeg ABI layout assertions")]
    FfmpegLayout,
    #[command(about = "refit rikka-ltc's GGX area-light tables")]
    Ltc,
    #[command(about = "regenerate the SDK's committed language bindings from its IDL")]
    Sdk,
    #[command(
        about = "regenerate the committed settings catalog from the crates that own each domain"
    )]
    Settings,
    #[command(
        about = "regenerate the committed resolved palettes of the built-in themes the websites read"
    )]
    Themes,
    #[command(about = "refresh the committed public suffix list and its test vectors")]
    PublicSuffix,
    #[command(
        about = "pin Minecraft, Fabric Loader, Vineflower and the protocol translators for \
                 //minecraft, newest stable by default"
    )]
    Minecraft {
        #[arg(
            long,
            help = "pin this Minecraft version instead of the latest release"
        )]
        version: Option<String>,
        #[arg(
            long,
            help = "pin this Fabric Loader version instead of the latest stable one"
        )]
        loader: Option<String>,
    },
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
    #[command(
        about = "build Rikka Client's jar, its native libraries for Linux and Windows and the \
                 manifest the launcher reads"
    )]
    Client {
        #[arg(long, help = "the client's version, MAJOR.MINOR.PATCH")]
        version: String,
        #[arg(long, help = "folder that receives the files")]
        out: PathBuf,
    },
}

#[derive(Args)]
struct GeckoArgs {
    #[arg(
        long,
        global = true,
        value_name = "DIR",
        help = "folder holding the Firefox tree (default .bazel/gecko)"
    )]
    work: Option<PathBuf>,
    #[command(subcommand)]
    task: GeckoTask,
}

#[derive(Subcommand)]
enum GeckoTask {
    #[command(about = "check out the pinned Firefox, apply the patches and add the Rikka project")]
    Assemble,
    #[command(about = "turn edits in the Firefox tree into engine/gecko/patches")]
    ExportPatches,
    #[command(about = "carry the patches onto the newest Firefox release and pin it")]
    Follow,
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
        help = "build with `--config=release` instead of the development configuration"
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

fn main() -> Result<()> {
    let task = Xtask::parse().task;
    let workspace = bazel::workspace()?;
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
            dist::build(
                &workspace,
                &components,
                Version::parse(&version)?,
                &bazel::invoked_at(&out)?,
            )
            .map(drop)
        }
        Task::Dist(DistTask::Publish { entries, into }) => {
            dist::publish(&bazel::invoked_at(&entries)?, &bazel::invoked_at(&into)?)
        }
        Task::Dist(DistTask::Windows { version, out }) => dist::windows(
            &workspace,
            Version::parse(&version)?,
            &bazel::invoked_at(&out)?,
        )
        .map(drop),
        Task::Dist(DistTask::Client { version, out }) => dist::client(
            &workspace,
            Version::parse(&version)?,
            None,
            &bazel::invoked_at(&out)?,
        )
        .map(drop),
        Task::Release { bump, dry_run } => release::release(&workspace, &bump.bump()?, dry_run),
        Task::ReleaseStage {
            stage,
            bump,
            work,
            dry_run,
        } => release::stage(
            &workspace,
            stage,
            bump.as_ref(),
            &bazel::invoked_at(&work)?,
            dry_run,
        ),
        Task::Gecko(GeckoArgs { work, task }) => {
            let work = work.map(|work| bazel::invoked_at(&work)).transpose()?;
            let engine = gecko::Engine::new(&workspace, work);
            match task {
                GeckoTask::Assemble => engine.assemble(),
                GeckoTask::ExportPatches => engine.export_patches(),
                GeckoTask::Follow => engine.follow(),
            }
        }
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
        Task::EmojiData => unicode::emoji(&workspace),
        Task::FfmpegLayout => ffmpeg_layout::run(&workspace),
        Task::Ltc => ltc::run(&workspace),
        Task::Sdk => sdk::regenerate(&workspace),
        Task::Settings => settings::regenerate(&workspace),
        Task::Themes => themes::regenerate(&workspace),
        Task::PublicSuffix => public_suffix::refresh(&workspace),
        Task::Minecraft { version, loader } => minecraft::pin(
            &workspace,
            minecraft::Request {
                minecraft: version,
                loader,
            },
        ),
    }
}
