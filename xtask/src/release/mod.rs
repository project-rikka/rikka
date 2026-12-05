mod cachix;
mod forwarding;
mod git;
mod github;
mod verify;
mod version;

use std::path::{Path, PathBuf};

use anyhow::{Context, Result, bail};

pub(crate) use self::version::{Bump, Version};

use self::cachix::Cachix;
use self::git::{BRANCH, Git};
use self::github::{GithubRelease, State};
use crate::bazel::{self, Profile};
use crate::components::COMPONENTS;
use crate::dist::{self, RELEASE, Release, Stored};
use crate::host;
use crate::shipped::{Component, Program, named};

const PRODUCT: &str = "Rikka";

const WORK: &str = ".bazel/release";

const INSTALLER: Program = named("//installer:rikka-installer", "rikka-installer");

const INSTALLER_PACKAGE: &str = "installer";

const PROGRAMS: &str = "bin";

const LAUNCHER: &str = "launcher";

struct Work {
    root: PathBuf,
    roots: PathBuf,
    installer: PathBuf,
    archives: PathBuf,
    client: PathBuf,
    release: PathBuf,
    index: PathBuf,
    forwarding: PathBuf,
}

impl Work {
    fn new(workspace: &Path) -> Work {
        let root = workspace.join(WORK);
        Work {
            roots: root.join("roots"),
            installer: root.join("installer"),
            archives: root.join("archives"),
            client: root.join("client"),
            release: root.join("release.json"),
            index: root.join("index"),
            forwarding: root.join("packages"),
            root,
        }
    }
}

pub(crate) fn release(workspace: &Path, bump: &Bump) -> Result<()> {
    let git = Git::at(workspace);
    git.require_tip()?;
    let version = bump.apply(PRODUCT, git.latest_version()?)?;
    let tag = version.tag();
    let title = format!("{PRODUCT} {version}");
    let github = GithubRelease::new(tag.clone());
    match github.state()? {
        State::Absent => {}
        State::Draft => {
            println!("discarding the draft {github} that an unfinished release left");
            github.discard_draft()?;
        }
        State::Published => bail!("{github} is already released"),
    }
    let cachix = Cachix::new(workspace)?;

    let work = Work::new(workspace);
    host::reset_dir(&work.root)?;
    let components: Vec<&'static Component> = COMPONENTS.iter().collect();
    let mut distribution = dist::build(workspace, &components, version, &work.roots)?;
    let installer = installer(workspace, version, &work)?;
    distribution.add_source(INSTALLER_PACKAGE, &installer.path)?;
    let windows = dist::windows(workspace, version, &work.archives)?;
    let launcher = windows
        .get(LAUNCHER)
        .with_context(|| format!("no Windows ZIP of the {LAUNCHER} was built"))?;
    let client = dist::client(workspace, version, Some(launcher), &work.client)?;
    let published: Vec<PathBuf> = windows.values().cloned().chain(client).collect();

    let mut release = Release {
        installer: Some(installer.artifact),
        ..Release::default()
    };
    release.merge(distribution.fragments);
    release.write(&work.release)?;
    let commit = git.commit_file(&work.release, RELEASE, &title, &work.index)?;
    git.tag(&tag, &commit, &title)?;
    let outputs = verify::verify(workspace, &commit, &release, INSTALLER_PACKAGE)?;

    cachix.push(
        distribution
            .sources
            .values()
            .chain(&outputs)
            .map(PathBuf::as_path),
    )?;
    for (pin, path) in &distribution.sources {
        cachix.pin(pin, path)?;
    }
    git.push_release(&commit, &tag)?;
    github.publish(&title, &published)?;
    forwarding::forward(workspace, &work.forwarding)?;
    println!("released {title}; pull {BRANCH} for its release commit");
    Ok(())
}

fn installer(workspace: &Path, version: Version, work: &Work) -> Result<Stored> {
    let built = bazel::build(workspace, Profile::Installer, [INSTALLER.target])?;
    let program = work.installer.join(PROGRAMS).join(INSTALLER.installed);
    host::copy(built.program(&INSTALLER)?, &program)?;
    host::set_mode(&program, 0o755)?;
    dist::store(
        &work.installer,
        &format!("{}-{version}", INSTALLER.installed),
        &work.roots,
    )
}
