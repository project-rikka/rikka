mod cachix;
mod forwarding;
mod git;
mod github;
mod handoff;
mod iso;
mod verify;
mod version;
mod workflow;

use std::path::{Path, PathBuf};

use anyhow::{Context, Result, bail};
use clap::ValueEnum;

pub(crate) use self::version::{Bump, Version};

use self::cachix::Cachix;
use self::git::{BRANCH, Git};
use self::github::{GithubRelease, State};
use self::handoff::{Plan, Shipment};
use crate::components::COMPONENTS;
use crate::dist::{self, RELEASE, Release};
use crate::shipped::Component;
use crate::{host, nix};

const PRODUCT: &str = "Rikka";

const LAUNCHER: &str = "launcher";

/// One step of the release workflow; each runs in its own CI job and hands the next ones files in
/// the shared work folder.
#[derive(Clone, Copy, Debug, PartialEq, Eq, ValueEnum)]
pub(crate) enum Stage {
    /// Builds the Linux components, pushes their trees to Cachix, commits and tags `release.json`.
    Packages,
    /// Builds the Windows ZIPs and Rikka Client.
    Assets,
    /// Builds every package of the release commit and pushes them to Cachix.
    Verify,
    /// Builds the live medium of the release commit.
    Live,
    /// Pins the trees, pushes the release commit and tag and publishes the GitHub release.
    Publish,
}

struct Work {
    roots: PathBuf,
    release: PathBuf,
    index: PathBuf,
    plan: PathBuf,
    bundle: PathBuf,
    shipment: PathBuf,
    windows: PathBuf,
    client: PathBuf,
    live: PathBuf,
    forwarding: PathBuf,
    root: PathBuf,
}

impl Work {
    fn new(root: &Path) -> Work {
        Work {
            roots: root.join("roots"),
            release: root.join("release.json"),
            index: root.join("index"),
            plan: root.join("plan.json"),
            bundle: root.join("release.bundle"),
            shipment: root.join("shipment.json"),
            windows: root.join("windows"),
            client: root.join("client"),
            live: root.join("live"),
            forwarding: root.join("packages"),
            root: root.to_owned(),
        }
    }
}

/// Starts the release workflow for the tip of main, which must be this checkout's HEAD, and
/// follows it until it publishes or fails.
pub(crate) fn release(workspace: &Path, bump: &Bump, dry_run: bool) -> Result<()> {
    let git = Git::at(workspace);
    git.require_tip()?;
    let version = next_version(&git, bump)?;
    match dry_run {
        true => println!("rehearsing the release of {PRODUCT} {version} on GitHub Actions"),
        false => println!("releasing {PRODUCT} {version} on GitHub Actions"),
    }
    workflow::run(bump, dry_run)
}

/// The flake of the workspace's repository at `commit`, readable from a shallow clone.
pub(crate) fn flake_at(workspace: &Path, commit: &str) -> String {
    format!("git+file://{}?rev={commit}&shallow=1", workspace.display())
}

pub(crate) fn stage(
    workspace: &Path,
    stage: Stage,
    bump: Option<&Bump>,
    work: &Path,
    dry_run: bool,
) -> Result<()> {
    let work = Work::new(work);
    let bump = || bump.with_context(|| format!("the {stage:?} stage needs --bump"));
    match stage {
        Stage::Packages => packages(workspace, bump()?, &work),
        Stage::Assets => assets(workspace, bump()?, &work),
        Stage::Verify => verify(workspace, &work),
        Stage::Live => live(workspace, &work),
        Stage::Publish => publish(workspace, &work, dry_run),
    }
}

fn next_version(git: &Git, bump: &Bump) -> Result<Version> {
    let version = bump.apply(PRODUCT, git.latest_version()?)?;
    if GithubRelease::new(version.tag()).state()? == State::Published {
        bail!("{PRODUCT} {version} is already released");
    }
    Ok(version)
}

fn title(version: Version) -> String {
    format!("{PRODUCT} {version}")
}

fn packages(workspace: &Path, bump: &Bump, work: &Work) -> Result<()> {
    let git = Git::at(workspace);
    git.require_tip()?;
    let version = next_version(&git, bump)?;
    let cachix = Cachix::new(workspace)?;
    host::reset_dir(&work.roots)?;
    let components: Vec<&'static Component> = COMPONENTS.iter().collect();
    let distribution = dist::build(workspace, &components, version, &work.roots)?;
    cachix.push(distribution.sources.values().map(PathBuf::as_path))?;

    let mut release = Release::default();
    release.merge(distribution.fragments);
    release.write(&work.release)?;
    let title = title(version);
    let commit = git.commit_file(&work.release, RELEASE, &title, &work.index)?;
    git.tag(&version.tag(), &commit, &title)?;
    git.bundle(&version.tag(), &work.bundle)?;
    Plan {
        version: version.to_string(),
        commit,
        packages: release.components.into_keys().collect(),
        sources: distribution.sources,
    }
    .write(&work.plan)
}

fn assets(workspace: &Path, bump: &Bump, work: &Work) -> Result<()> {
    let git = Git::at(workspace);
    git.require_tip()?;
    let version = next_version(&git, bump)?;
    host::reset_dir(&work.windows)?;
    host::reset_dir(&work.client)?;
    let windows = dist::windows(workspace, version, &work.windows)?;
    let launcher = windows
        .get(LAUNCHER)
        .with_context(|| format!("no Windows ZIP of the {LAUNCHER} was built"))?;
    let client = dist::client(workspace, version, Some(launcher), &work.client)?;
    let files = windows
        .values()
        .cloned()
        .chain(client)
        .map(|file| {
            file.strip_prefix(&work.root)
                .map(Path::to_owned)
                .with_context(|| format!("{} lies outside the work folder", file.display()))
        })
        .collect::<Result<_>>()?;
    Shipment {
        version: version.to_string(),
        files,
    }
    .write(&work.shipment)
}

fn verify(workspace: &Path, work: &Work) -> Result<()> {
    let plan = Plan::read(&work.plan)?;
    Git::at(workspace).import(&work.bundle)?;
    let outputs = verify::verify(workspace, &plan.commit, &plan.packages)?;
    Cachix::new(workspace)?.push(outputs.iter().map(PathBuf::as_path))
}

fn live(workspace: &Path, work: &Work) -> Result<()> {
    let plan = Plan::read(&work.plan)?;
    Git::at(workspace).import(&work.bundle)?;
    host::reset_dir(&work.live)?;
    iso::build(workspace, &plan.commit, &work.live).map(drop)
}

fn publish(workspace: &Path, work: &Work, dry_run: bool) -> Result<()> {
    let plan = Plan::read(&work.plan)?;
    let shipment = Shipment::read(&work.shipment)?;
    shipment.require_version(&plan)?;
    let version = plan.version()?;
    let title = title(version);
    let files: Vec<PathBuf> = shipment
        .files
        .iter()
        .map(|file| work.root.join(file))
        .chain(listed(&work.live)?)
        .collect();
    let git = Git::at(workspace);
    git.import(&work.bundle)?;

    if dry_run {
        println!(
            "{title} would commit {} on {BRANCH} and publish:",
            plan.commit
        );
        for file in &files {
            println!("  {}", file.display());
        }
        return Ok(());
    }
    let github = GithubRelease::new(version.tag());
    match github.state()? {
        State::Absent => {}
        State::Draft => {
            println!("discarding the draft {github} that an unfinished release left");
            github.discard_draft()?;
        }
        State::Published => bail!("{github} is already released"),
    }
    let cachix = Cachix::new(workspace)?;
    nix::realise(plan.sources.values().map(PathBuf::as_path))?;
    for (pin, path) in &plan.sources {
        cachix.pin(pin, path)?;
    }
    git.push_release(&plan.commit, &version.tag())?;
    github.publish(&title, &files)?;
    forwarding::forward(workspace, &work.forwarding)?;
    println!("released {title}; pull {BRANCH} for its release commit");
    Ok(())
}

fn listed(folder: &Path) -> Result<Vec<PathBuf>> {
    let mut files = Vec::new();
    for entry in
        std::fs::read_dir(folder).with_context(|| format!("failed to list {}", folder.display()))?
    {
        files.push(
            entry
                .with_context(|| format!("failed to list {}", folder.display()))?
                .path(),
        );
    }
    files.sort();
    Ok(files)
}
