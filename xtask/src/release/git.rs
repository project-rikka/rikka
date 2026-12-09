use std::path::Path;
use std::process::Command;

use anyhow::{Context, Result, bail};

use crate::host;
use crate::release::Version;

pub(super) const BRANCH: &str = "main";

const REMOTE: &str = "origin";

const TAG_PREFIX: &str = "refs/tags/v";

const INDEX_VARIABLE: &str = "GIT_INDEX_FILE";

const FILE_MODE: &str = "100644";

const GH_CREDENTIALS: &str = "credential.helper=!gh auth git-credential";

pub(super) struct Git<'a> {
    root: &'a Path,
}

impl<'a> Git<'a> {
    pub(super) fn at(root: &'a Path) -> Git<'a> {
        Git { root }
    }

    pub(super) fn require_tip(&self) -> Result<()> {
        if !self.output(&["status", "--porcelain"])?.trim().is_empty() {
            bail!("the checkout has uncommitted changes; commit and push them before releasing");
        }
        self.run(&["fetch", "--quiet", REMOTE, BRANCH])?;
        let head = self.output(&["rev-parse", "HEAD"])?;
        let upstream = self.output(&["rev-parse", &format!("{REMOTE}/{BRANCH}")])?;
        if head.trim() != upstream.trim() {
            bail!(
                "HEAD is not {REMOTE}/{BRANCH}; release from the tip of {BRANCH} so its release \
                 commit lands there"
            );
        }
        Ok(())
    }

    pub(super) fn latest_version(&self) -> Result<Option<Version>> {
        let listed = self.output(&["ls-remote", "--tags", "--refs", REMOTE, "v*"])?;
        let mut latest = None;
        for line in listed.lines() {
            let version = line
                .split_once('\t')
                .and_then(|(_, reference)| reference.strip_prefix(TAG_PREFIX))
                .with_context(|| format!("git ls-remote printed an unexpected line: {line}"))?;
            latest = latest.max(Some(Version::parse(version)?));
        }
        Ok(latest)
    }

    pub(super) fn commit_file(
        &self,
        file: &Path,
        into: &str,
        message: &str,
        index: &Path,
    ) -> Result<String> {
        let blob = host::output(self.command()?.args(["hash-object", "-w"]).arg(file))?;
        host::remove(index)?;
        self.indexed(index, &["read-tree", "HEAD"])?;
        let entry = format!("{FILE_MODE},{},{into}", blob.trim());
        self.indexed(index, &["update-index", "--add", "--cacheinfo", &entry])?;
        let tree = self.indexed(index, &["write-tree"])?;
        let commit = self.output(&["commit-tree", tree.trim(), "-p", "HEAD", "-m", message])?;
        Ok(commit.trim().to_owned())
    }

    pub(super) fn tag(&self, tag: &str, commit: &str, message: &str) -> Result<()> {
        self.run(&[
            "tag",
            "--force",
            "--annotate",
            "--message",
            message,
            tag,
            commit,
        ])
    }

    /// Writes the tag and the commit it names into a bundle that needs only the current HEAD.
    pub(super) fn bundle(&self, tag: &str, bundle: &Path) -> Result<()> {
        host::create_parent(bundle)?;
        host::run(
            self.command()?
                .args(["bundle", "create", "--quiet"])
                .arg(bundle)
                .args([&format!("refs/tags/{tag}"), "^HEAD"]),
        )
    }

    pub(super) fn import(&self, bundle: &Path) -> Result<()> {
        host::run(
            self.command()?
                .args(["fetch", "--quiet"])
                .arg(bundle)
                .arg("refs/tags/*:refs/tags/*"),
        )
    }

    pub(super) fn push_release(&self, commit: &str, tag: &str) -> Result<()> {
        self.push(&[
            &format!("{commit}:refs/heads/{BRANCH}"),
            &format!("refs/tags/{tag}"),
        ])
    }

    pub(super) fn commit_all(&self, message: &str) -> Result<bool> {
        self.run(&["add", "--all"])?;
        let unchanged = self
            .command()?
            .args(["diff", "--cached", "--quiet"])
            .status()
            .context("failed to run git diff")?
            .success();
        if unchanged {
            return Ok(false);
        }
        self.run(&["commit", "--quiet", "--message", message])?;
        Ok(true)
    }

    pub(super) fn push_head(&self) -> Result<()> {
        self.push(&[&format!("HEAD:refs/heads/{BRANCH}")])
    }

    fn push(&self, refspecs: &[&str]) -> Result<()> {
        host::run(
            self.command()?
                .args(["-c", "credential.helper=", "-c", GH_CREDENTIALS])
                .args(["push", "--atomic", "--quiet", REMOTE])
                .args(refspecs),
        )
    }

    fn indexed(&self, index: &Path, args: &[&str]) -> Result<String> {
        host::output(self.command()?.env(INDEX_VARIABLE, index).args(args))
    }

    fn output(&self, args: &[&str]) -> Result<String> {
        host::output(self.command()?.args(args))
    }

    fn run(&self, args: &[&str]) -> Result<()> {
        host::run(self.command()?.args(args))
    }

    fn command(&self) -> Result<Command> {
        let mut command = host::clean_command(&host::require("git")?);
        command.current_dir(self.root);
        Ok(command)
    }
}
