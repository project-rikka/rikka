use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

use anyhow::{Context, Result, bail};
use serde::Deserialize;
use serde::de::DeserializeOwned;

use crate::store::Store;
use crate::toolchain::Toolchain;

const UNATTENDED: &str = "CI";
const MANIFEST: &str = "Cargo.toml";

#[derive(Debug, Deserialize)]
pub(crate) struct UnitGraph {
    pub(crate) units: Vec<Unit>,
    pub(crate) roots: Vec<usize>,
}

#[derive(Debug, Deserialize)]
pub(crate) struct Unit {
    pub(crate) pkg_id: String,
    pub(crate) target: Target,
    pub(crate) profile: Profile,
    pub(crate) platform: Option<String>,
    pub(crate) mode: Mode,
    pub(crate) features: Vec<String>,
    pub(crate) dependencies: Vec<Dependency>,
}

#[derive(Debug, Deserialize)]
pub(crate) struct Target {
    pub(crate) kind: Vec<String>,
    pub(crate) crate_types: Vec<String>,
    pub(crate) name: String,
    pub(crate) src_path: PathBuf,
    pub(crate) edition: String,
}

impl Target {
    pub(crate) fn is(&self, kind: &str) -> bool {
        self.kind.iter().any(|each| each == kind)
    }

    pub(crate) fn is_proc_macro(&self) -> bool {
        self.is("proc-macro")
    }

    pub(crate) fn runs_at_build(&self) -> bool {
        self.is_proc_macro() || self.is("custom-build")
    }

    pub(crate) fn is_library(&self) -> bool {
        self.is_proc_macro()
            || self
                .kind
                .iter()
                .any(|kind| matches!(kind.as_str(), "lib" | "rlib" | "dylib"))
    }

    pub(crate) fn crate_name(&self) -> String {
        self.name.replace('-', "_")
    }
}

#[derive(Clone, Copy, Debug, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "kebab-case")]
pub(crate) enum Mode {
    Build,
    Check,
    Test,
    Doc,
    Doctest,
    RunCustomBuild,
}

#[derive(Debug, Deserialize)]
pub(crate) struct Profile {
    pub(crate) opt_level: String,
    pub(crate) lto: String,
    #[serde(default)]
    pub(crate) codegen_backend: Option<String>,
    pub(crate) codegen_units: Option<u32>,
    pub(crate) debuginfo: Option<serde_json::Value>,
    pub(crate) debug_assertions: bool,
    pub(crate) overflow_checks: bool,
    pub(crate) panic: String,
    pub(crate) strip: Strip,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "lowercase")]
pub(crate) enum Strip {
    Resolved(StripLevel),
    Deferred(StripLevel),
}

impl Strip {
    pub(crate) fn level(&self) -> &str {
        let (Self::Resolved(level) | Self::Deferred(level)) = self;
        match level {
            StripLevel::None => "none",
            StripLevel::Named(name) => name,
        }
    }
}

#[derive(Debug, Deserialize)]
pub(crate) enum StripLevel {
    None,
    Named(String),
}

impl Profile {
    pub(crate) fn has_lto(&self) -> bool {
        !matches!(self.lto.as_str(), "false" | "off")
    }

    pub(crate) fn debuginfo(&self) -> Option<String> {
        match self.debuginfo.as_ref()? {
            serde_json::Value::Number(level) if level.as_u64() != Some(0) => {
                Some(level.to_string())
            }
            serde_json::Value::String(level) if level != "none" => Some(level.clone()),
            _ => None,
        }
    }
}

#[derive(Debug, Deserialize)]
pub(crate) struct Dependency {
    pub(crate) index: usize,
    pub(crate) extern_crate_name: String,
}

#[derive(Debug, Deserialize)]
pub(crate) struct Metadata {
    pub(crate) packages: Vec<Package>,
    pub(crate) workspace_members: Vec<String>,
}

#[derive(Debug, Deserialize)]
pub(crate) struct Package {
    pub(crate) id: String,
    pub(crate) name: String,
    pub(crate) version: String,
    pub(crate) manifest_path: PathBuf,
    source: Option<String>,
    pub(crate) features: BTreeMap<String, Vec<String>>,
    pub(crate) dependencies: Vec<Requirement>,
    pub(crate) targets: Vec<Target>,
    pub(crate) links: Option<String>,
    pub(crate) authors: Vec<String>,
    pub(crate) description: Option<String>,
    pub(crate) homepage: Option<String>,
    pub(crate) repository: Option<String>,
    pub(crate) license: Option<String>,
    pub(crate) license_file: Option<String>,
    pub(crate) readme: Option<String>,
    pub(crate) rust_version: Option<String>,
    #[serde(default)]
    metadata: Option<PackageMetadata>,
}

#[derive(Debug, Deserialize)]
pub(crate) struct Requirement {
    pub(crate) name: String,
    pub(crate) rename: Option<String>,
    pub(crate) kind: Option<RequirementKind>,
    pub(crate) target: Option<String>,
    pub(crate) path: Option<PathBuf>,
}

#[derive(Clone, Copy, Debug, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub(crate) enum RequirementKind {
    Dev,
    Build,
}

impl Requirement {
    pub(crate) fn applies_to(&self, platform: Platform) -> bool {
        let Some(condition) = &self.target else {
            return true;
        };
        let only_windows = condition.contains("windows");
        let only_linux = condition.contains("linux") || condition.contains("unix");
        match platform {
            Platform::Linux => !only_windows,
            Platform::Windows => !only_linux,
        }
    }
}

#[derive(Clone, Copy, Debug, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub(crate) enum Platform {
    Linux,
    Windows,
}

#[derive(Debug, Default, Deserialize)]
struct PackageMetadata {
    #[serde(default)]
    rikka: Declared,
}

#[derive(Clone, Debug, Default, Deserialize)]
#[serde(rename_all = "kebab-case", deny_unknown_fields)]
pub(crate) struct Declared {
    pub(crate) visibility: Option<Vec<String>>,
    #[serde(default)]
    pub(crate) test_only: bool,
    pub(crate) platforms: Option<Vec<Platform>>,
    #[serde(default)]
    pub(crate) inputs: Vec<String>,
    pub(crate) build_shards: Option<usize>,
    #[serde(default)]
    pub(crate) archives: BTreeMap<String, Archive>,
    #[serde(default)]
    pub(crate) beside: Vec<String>,
    #[serde(default)]
    pub(crate) test: BTreeMap<String, DeclaredTest>,
    #[serde(default, rename = "windows")]
    _windows: serde::de::IgnoredAny,
}

#[derive(Clone, Debug, Deserialize)]
pub(crate) struct Archive {
    pub(crate) url: String,
    pub(crate) sha256: String,
}

#[derive(Clone, Debug, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub(crate) struct DeclaredTest {
    pub(crate) inputs: Vec<String>,
    pub(crate) gpu: bool,
    pub(crate) chromium: bool,
    pub(crate) large: bool,
    pub(crate) shared: bool,
    pub(crate) hrtf: bool,
    pub(crate) limit: u32,
    pub(crate) shards: usize,
}

impl Default for DeclaredTest {
    fn default() -> Self {
        Self {
            inputs: Vec::new(),
            gpu: false,
            chromium: false,
            large: false,
            shared: false,
            hrtf: false,
            limit: 60,
            shards: 1,
        }
    }
}

impl Package {
    pub(crate) fn root(&self) -> Result<&Path> {
        self.manifest_path
            .parent()
            .with_context(|| format!("{} has no folder", self.manifest_path.display()))
    }

    pub(crate) fn is_ours(&self) -> bool {
        self.source.is_none()
    }

    pub(crate) fn declared(&self) -> Declared {
        self.metadata
            .as_ref()
            .map(|metadata| metadata.rikka.clone())
            .unwrap_or_default()
    }

    pub(crate) fn runs_on(&self, platform: Platform) -> bool {
        self.metadata
            .as_ref()
            .and_then(|metadata| metadata.rikka.platforms.as_ref())
            .is_none_or(|platforms| platforms.contains(&platform))
    }
}

#[derive(Deserialize)]
struct WorkspaceManifest {
    workspace: WorkspaceTable,
}

#[derive(Deserialize)]
struct WorkspaceTable {
    members: Vec<String>,
    #[serde(default)]
    lints: BTreeMap<String, BTreeMap<String, Lint>>,
}

#[derive(Deserialize)]
#[serde(untagged)]
enum Lint {
    Level(String),
    Detailed {
        level: String,
        #[serde(default)]
        priority: i32,
    },
}

fn workspace_manifest(workspace: &Path) -> Result<WorkspaceTable> {
    let path = workspace.join(MANIFEST);
    let text = std::fs::read_to_string(&path)
        .with_context(|| format!("failed to read {}", path.display()))?;
    let manifest: WorkspaceManifest =
        toml::from_str(&text).with_context(|| format!("failed to parse {}", path.display()))?;
    Ok(manifest.workspace)
}

pub(crate) fn lint_flags(workspace: &Path) -> Result<Vec<String>> {
    let mut lints: Vec<(i32, String, String)> = workspace_manifest(workspace)?
        .lints
        .into_iter()
        .flat_map(|(tool, lints)| {
            lints.into_iter().map(move |(name, lint)| {
                let (level, priority) = match lint {
                    Lint::Level(level) => (level, 0),
                    Lint::Detailed { level, priority } => (level, priority),
                };
                let name = match tool.as_str() {
                    "rust" => name,
                    _ => format!("{tool}::{name}"),
                };
                (priority, name, level)
            })
        })
        .collect();
    lints.sort_by(|a, b| a.0.cmp(&b.0).then_with(|| b.1.cmp(&a.1)));
    Ok(lints
        .into_iter()
        .map(|(_, name, level)| format!("--{level}={name}"))
        .collect())
}

#[derive(Debug)]
pub(crate) struct Cargo<'a> {
    pub(crate) toolchain: &'a Toolchain,
    pub(crate) root: &'a Path,
    pub(crate) workspace: &'a Path,
    pub(crate) store: &'a Store,
}

impl Cargo<'_> {
    pub(crate) fn state(&self) -> Result<String> {
        let mut hasher = blake3::Hasher::new();
        let mut add = |bytes: &[u8]| {
            hasher.update(&(bytes.len() as u64).to_le_bytes());
            hasher.update(bytes);
        };
        add(self.toolchain.rust.as_os_str().as_encoded_bytes());
        add(self.workspace.as_os_str().as_encoded_bytes());
        for file in [MANIFEST, "Cargo.lock", ".cargo/config.toml"] {
            add(&std::fs::read(self.workspace.join(file)).unwrap_or_default());
        }
        let mut members = members(self.root, &workspace_manifest(self.root)?.members)?;
        if self.workspace != self.root {
            add(&std::fs::read(self.root.join(MANIFEST)).unwrap_or_default());
            members.extend(self::members(
                self.workspace,
                &workspace_manifest(self.workspace)?.members,
            )?);
        }
        for member in members {
            add(member.as_os_str().as_encoded_bytes());
            add(&std::fs::read(member.join(MANIFEST)).unwrap_or_default());
            for target in ["build.rs", "src/lib.rs", "src/main.rs"] {
                add(&[u8::from(member.join(target).exists())]);
            }
        }
        Ok(hasher.finalize().to_hex().to_string())
    }

    pub(crate) fn metadata(&self, state: &str) -> Result<Metadata> {
        self.answer(state, &["metadata", "--format-version=1"])
    }

    pub(crate) fn unit_graph(&self, state: &str, command: &[String]) -> Result<UnitGraph> {
        let arguments: Vec<&str> = command
            .iter()
            .map(String::as_str)
            .chain(["--unit-graph", "-Zunstable-options"])
            .collect();
        self.answer(state, &arguments)
    }

    fn answer<T: DeserializeOwned>(&self, state: &str, arguments: &[&str]) -> Result<T> {
        let key = format!(
            "cargo-{}",
            blake3::hash(format!("{state} {}", arguments.join("\0")).as_bytes()).to_hex()
        );
        if let Some(answer) = self
            .store
            .plan(&key)
            .and_then(|bytes| serde_json::from_slice(&bytes).ok())
        {
            return Ok(answer);
        }
        let output = Command::new(self.toolchain.program("cargo"))
            .arg("--quiet")
            .args(std::env::var_os(UNATTENDED).map(|_| "--locked"))
            .args(arguments)
            .current_dir(self.workspace)
            .env("RUSTC", self.toolchain.program("rustc"))
            .stderr(Stdio::inherit())
            .output()
            .context("failed to start cargo")?;
        if !output.status.success() {
            bail!("cargo {} failed: {}", arguments[0], output.status);
        }
        let answer = serde_json::from_slice(&output.stdout)
            .with_context(|| format!("failed to read what cargo {} answered", arguments[0]))?;
        self.store.remember_plan(&key, &output.stdout)?;
        Ok(answer)
    }
}

fn members(workspace: &Path, patterns: &[String]) -> Result<Vec<PathBuf>> {
    let mut found = BTreeSet::new();
    for pattern in patterns {
        let mut folders = vec![workspace.to_owned()];
        for part in pattern.split('/') {
            if part != "*" {
                folders.iter_mut().for_each(|folder| folder.push(part));
                continue;
            }
            let mut inner = Vec::new();
            for folder in &folders {
                let Ok(listing) = std::fs::read_dir(folder) else {
                    continue;
                };
                inner.extend(listing.filter_map(|entry| Some(entry.ok()?.path())));
            }
            folders = inner;
        }
        found.extend(
            folders
                .into_iter()
                .filter(|folder| folder.join(MANIFEST).exists()),
        );
    }
    Ok(found.into_iter().collect())
}
