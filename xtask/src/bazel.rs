use std::collections::{BTreeMap, BTreeSet};
use std::fmt;
use std::path::{Path, PathBuf};
use std::process::Command;

use anyhow::{Context, Result, bail};
use serde::Deserialize;
use sha2::{Digest, Sha256};

use crate::host;
use crate::shipped::Program;

const WORKSPACE: &str = "BUILD_WORKSPACE_DIRECTORY";

const WORKING_DIRECTORY: &str = "BUILD_WORKING_DIRECTORY";

const MODE: &str = "RIKKA_BAZEL";

const REALISE: &str = "--config=realise";

const DOWNLOAD: &str = "--remote_download_toplevel";

const VERSION_SETTING: &str = "--//bazel/version:version";

const OUTPUTS: &str = "--starlark:expr=json.encode({\
    'label': str(target.label), \
    'files': [{'name': file.short_path, 'path': file.path} for file in target.files.to_list()]})";

const FETCH_OUTPUTS: &str = "--fetch_outputs=true";

const OUTPUTS_MANIFEST: &str = "--outputs_manifest";

const FETCH_ARTIFACTS: &str = "--fetch_artifacts=true";

const OUTPUT_DIR: &str = "--output_dir";

const RUNNER_ARTIFACTS: &str = "$BUILDBUDDY_ARTIFACTS_DIRECTORY";

const FETCHED_ARTIFACTS: &str = "artifacts";

const MANIFEST: &str = "outputs.json";

const QUERY_RESULT: &str = "query";

const SCRATCH: &str = ".bazel/xtask";

const ANSWERS: &str = ".bazel/xtask/answers";

/// The files a query of the workspace's own targets reads, as `git ls-files` pathspecs: build
/// files and the Starlark and module files they load.
const BUILD_GRAPH: &[&str] = &["*BUILD", "*BUILD.bazel", "*.bzl", "*MODULE.bazel"];

const REALISER: &str = "rikka-realise";

const EXECUTABLE_SUFFIX: &str = ".exe";

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum Profile {
    Release,
    Dev,
    Heap,
    Dist,
    Windows,
}

impl Profile {
    pub(crate) fn name(self) -> &'static str {
        match self {
            Self::Release => "release",
            Self::Dev => "dev",
            Self::Heap => "heapprofile",
            Self::Dist => "dist",
            Self::Windows => "windows",
        }
    }

    fn flags(self) -> &'static [&'static str] {
        match self {
            Self::Release => &["--config=release"],
            Self::Dev => &[],
            Self::Heap => &["--config=heapprofile"],
            Self::Dist => &["--config=dist"],
            Self::Windows => &["--config=windows", "--config=release"],
        }
    }
}

/// Where the shell's `bazel` runs Bazel: here, or on BuildBuddy's remote runners, which hand
/// back the outputs asked for.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Mode {
    Local,
    Remote,
}

impl Mode {
    fn current() -> Result<Self> {
        match std::env::var(MODE).as_deref() {
            Ok("local") => Ok(Self::Local),
            Ok("remote") => Ok(Self::Remote),
            _ => bail!("{MODE} names no Bazel; run inside `nix develop`"),
        }
    }
}

#[derive(Debug, Deserialize)]
pub(crate) struct Output {
    /// The file's path in the source tree or under the output tree's configuration folder.
    pub(crate) name: PathBuf,
    pub(crate) path: PathBuf,
}

#[derive(Debug, Deserialize)]
struct Built {
    label: String,
    files: Vec<Output>,
}

#[derive(Debug, Deserialize)]
struct Manifest {
    targets: Vec<Built>,
}

#[derive(Debug)]
pub(crate) struct BuildOutput {
    files: BTreeMap<String, Vec<Output>>,
}

fn key(label: &str) -> String {
    let label = label.trim_start_matches('@').trim_start_matches("//");
    match label.split_once(':') {
        Some(_) => label.to_owned(),
        None => format!("{label}:{}", label.rsplit('/').next().unwrap_or(label)),
    }
}

fn package_and_name(label: &str) -> (String, String) {
    let label = key(label);
    let (package, name) = label.split_once(':').expect("keys name their target");
    (package.to_owned(), name.to_owned())
}

impl BuildOutput {
    pub(crate) fn program(&self, program: &Program) -> Result<&Path> {
        let (_, name) = package_and_name(program.target);
        let windows = format!("{name}{EXECUTABLE_SUFFIX}");
        self.files(program.target)?
            .iter()
            .find(|output| {
                output
                    .name
                    .file_name()
                    .is_some_and(|file| file == name.as_str() || file == windows.as_str())
            })
            .map(|output| output.path.as_path())
            .with_context(|| format!("bazel built no executable for {}", program.target))
    }

    pub(crate) fn files(&self, target: &str) -> Result<&[Output]> {
        self.files
            .get(&key(target))
            .map(Vec::as_slice)
            .with_context(|| format!("bazel built nothing for {target}"))
    }

    pub(crate) fn only(&self, target: &str) -> Result<&Path> {
        match self.files(target)? {
            [output] => Ok(&output.path),
            _ => bail!("bazel did not build exactly one file for {target}"),
        }
    }

    /// The folder named after the target in its package's output folder, which holds its files.
    pub(crate) fn folder(&self, target: &str) -> Result<PathBuf> {
        let (package, name) = package_and_name(target);
        let folder = Path::new(&package).join(name);
        let output = self
            .files(target)?
            .first()
            .with_context(|| format!("bazel built nothing for {target}"))?;
        let within = output.name.strip_prefix(&folder).with_context(|| {
            format!(
                "{} lies outside {}",
                output.name.display(),
                folder.display()
            )
        })?;
        output
            .path
            .ancestors()
            .nth(within.components().count())
            .map(Path::to_owned)
            .with_context(|| format!("{} has no folder", output.path.display()))
    }

    pub(crate) fn within_package(&self, target: &str) -> Result<Vec<(&Path, &Path)>> {
        let (package, _) = package_and_name(target);
        self.files(target)?
            .iter()
            .map(|output| {
                output
                    .name
                    .strip_prefix(&package)
                    .map(|relative| (output.path.as_path(), relative))
                    .with_context(|| format!("{} lies outside {package}", output.name.display()))
            })
            .collect()
    }
}

/// The labels among a query's libraries that its targets depend on.
#[derive(Debug)]
pub(crate) struct Reached(BTreeSet<String>);

impl Reached {
    pub(crate) fn contains(&self, label: &str) -> bool {
        self.0.contains(&key(label))
    }
}

pub(crate) fn version_setting(version: impl fmt::Display) -> String {
    format!("{VERSION_SETTING}={version}")
}

pub(crate) fn workspace() -> Result<PathBuf> {
    std::env::var_os(WORKSPACE)
        .filter(|workspace| !workspace.is_empty())
        .map(PathBuf::from)
        .context("cannot locate workspace; run tasks as `bazel run //xtask -- <task>`")
}

pub(crate) fn invoked_at(path: &Path) -> Result<PathBuf> {
    if path.is_absolute() {
        return Ok(path.to_owned());
    }
    let directory = std::env::var_os(WORKING_DIRECTORY)
        .filter(|directory| !directory.is_empty())
        .context("cannot resolve relative paths; run tasks as `bazel run //xtask -- <task>`")?;
    Ok(PathBuf::from(directory).join(path))
}

pub(crate) fn build<'t>(
    workspace: &Path,
    profile: Profile,
    targets: impl IntoIterator<Item = &'t str>,
) -> Result<BuildOutput> {
    build_with(workspace, profile, &[], targets)
}

pub(crate) fn build_with<'t>(
    workspace: &Path,
    profile: Profile,
    settings: &[String],
    targets: impl IntoIterator<Item = &'t str>,
) -> Result<BuildOutput> {
    let targets: BTreeSet<&str> = targets.into_iter().collect();
    let targets: Vec<&str> = targets.into_iter().collect();
    let built = match Mode::current()? {
        Mode::Local => build_here(workspace, profile, settings, &targets)?,
        Mode::Remote => build_remotely(workspace, profile, settings, &targets)?,
    };
    Ok(BuildOutput {
        files: built
            .into_iter()
            .map(|built| (key(&built.label), built.files))
            .collect(),
    })
}

fn build_here(
    workspace: &Path,
    profile: Profile,
    settings: &[String],
    targets: &[&str],
) -> Result<Vec<Built>> {
    let command = |subcommand: &str| -> Result<Command> {
        let mut command = bazel(workspace)?;
        command
            .args([subcommand, REALISE])
            .args(profile.flags())
            .args(settings);
        Ok(command)
    };
    host::run(command("build")?.arg(DOWNLOAD).args(targets))?;
    let root = PathBuf::from(host::output(command("info")?.arg("execution_root"))?.trim());
    let printed = host::output(
        command("cquery")?
            .args(["--output=starlark", OUTPUTS])
            .arg(targets.join(" + ")),
    )?;
    printed
        .lines()
        .filter(|line| !line.trim().is_empty())
        .map(|line| {
            let mut built: Built = serde_json::from_str(line)
                .with_context(|| format!("bazel cquery printed an unexpected line: {line}"))?;
            for output in &mut built.files {
                output.path = root.join(&output.path);
            }
            Ok(built)
        })
        .collect()
}

fn build_remotely(
    workspace: &Path,
    profile: Profile,
    settings: &[String],
    targets: &[&str],
) -> Result<Vec<Built>> {
    let scratch = Scratch::new(workspace)?;
    let manifest = scratch.0.join(MANIFEST);
    host::run(
        bazel(workspace)?
            .arg(FETCH_OUTPUTS)
            .arg(format!("{OUTPUTS_MANIFEST}={}", manifest.display()))
            .arg("build")
            .arg(DOWNLOAD)
            .args(profile.flags())
            .args(settings)
            .args(targets),
    )?;
    let manifest: Manifest = serde_json::from_str(&host::read(&manifest)?)
        .with_context(|| format!("failed to parse {}", manifest.display()))?;
    scratch.remove()?;
    realise(
        workspace,
        manifest
            .targets
            .iter()
            .flat_map(|built| &built.files)
            .map(|output| output.path.as_path()),
    )?;
    Ok(manifest.targets)
}

/// Asks which of `libraries` the `targets` depend on.
pub(crate) fn reached<'l>(
    workspace: &Path,
    targets: &[&str],
    libraries: impl IntoIterator<Item = &'l str>,
) -> Result<Reached> {
    let libraries: Vec<&str> = libraries.into_iter().collect();
    if targets.is_empty() || libraries.is_empty() {
        return Ok(Reached(BTreeSet::new()));
    }
    let expression = format!(
        "set({}) intersect deps(set({}))",
        libraries.join(" "),
        targets.join(" ")
    );
    let printed = query_targets(workspace, &["--output=label", &expression])?;
    Ok(Reached(
        printed
            .lines()
            .map(str::trim)
            .filter(|line| !line.is_empty())
            .map(key)
            .collect(),
    ))
}

/// Answers a query of the workspace's own targets, which only its build files decide, from the
/// answer kept for the same query and build files when there is one.
fn query_targets(workspace: &Path, arguments: &[&str]) -> Result<String> {
    let answers = workspace.join(ANSWERS);
    let graph = answers.join(build_graph_digest(workspace)?);
    let answer = graph.join(digest(arguments.iter().map(|argument| argument.as_bytes())));
    if answer.is_file() {
        return host::read(&answer);
    }
    let printed = query(workspace, arguments)?;
    if !graph.is_dir() {
        host::reset_dir(&answers)?;
    }
    host::write(&answer, &printed)?;
    Ok(printed)
}

fn build_graph_digest(workspace: &Path) -> Result<String> {
    let listed = host::output(
        Command::new(host::require("git")?)
            .current_dir(workspace)
            .args([
                "ls-files",
                "-z",
                "--cached",
                "--others",
                "--exclude-standard",
                "--",
            ])
            .args(BUILD_GRAPH),
    )?;
    let mut files = Vec::new();
    for path in listed.split('\0').filter(|path| !path.is_empty()) {
        let contents = match std::fs::read(workspace.join(path)) {
            Ok(contents) => contents,
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => Vec::new(),
            Err(error) => return Err(error).with_context(|| format!("failed to read {path}")),
        };
        files.push((path, contents));
    }
    Ok(digest(files.iter().flat_map(|(path, contents)| {
        [path.as_bytes(), contents.as_slice()]
    })))
}

/// Digests the parts, each kept apart from the next.
fn digest<'p>(parts: impl IntoIterator<Item = &'p [u8]>) -> String {
    let mut digest = Sha256::new();
    for part in parts {
        digest.update((part.len() as u64).to_le_bytes());
        digest.update(part);
    }
    rikka_types::hex::encode(digest.finalize())
}

fn query(workspace: &Path, arguments: &[&str]) -> Result<String> {
    match Mode::current()? {
        Mode::Local => host::output(bazel(workspace)?.args(["query", REALISE]).args(arguments)),
        Mode::Remote => {
            let scratch = Scratch::new(workspace)?;
            host::run(
                bazel(workspace)?
                    .arg(FETCH_ARTIFACTS)
                    .arg(format!("{OUTPUT_DIR}={}", scratch.0.display()))
                    .arg("query")
                    .arg(format!("--output_file={RUNNER_ARTIFACTS}/{QUERY_RESULT}"))
                    .args(arguments),
            )?;
            let printed = host::read(&scratch.0.join(FETCHED_ARTIFACTS).join(QUERY_RESULT))?;
            scratch.remove()?;
            Ok(printed)
        }
    }
}

fn realise<'p>(workspace: &Path, paths: impl IntoIterator<Item = &'p Path>) -> Result<()> {
    host::run(
        Command::new(host::require(REALISER)?)
            .current_dir(workspace)
            .env(WORKSPACE, workspace)
            .args(paths),
    )
}

/// This process's own folder for what a remote command hands back.
struct Scratch(PathBuf);

impl Scratch {
    fn new(workspace: &Path) -> Result<Self> {
        let folder = workspace.join(SCRATCH).join(std::process::id().to_string());
        host::reset_dir(&folder)?;
        Ok(Self(folder))
    }

    fn remove(self) -> Result<()> {
        host::remove(&self.0)
    }
}

fn bazel(workspace: &Path) -> Result<Command> {
    let mut command = Command::new(host::require("bazel")?);
    command.current_dir(workspace);
    Ok(command)
}
