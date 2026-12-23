use std::collections::{BTreeMap, HashMap};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

use anyhow::{Context, Result, bail};
use serde::Deserialize;
use serde::de::DeserializeOwned;

use crate::toolchain::Toolchain;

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
    pub(crate) workspace_root: PathBuf,
    pub(crate) workspace_members: Vec<String>,
}

#[derive(Debug, Deserialize)]
pub(crate) struct Package {
    pub(crate) id: String,
    pub(crate) name: String,
    pub(crate) version: String,
    pub(crate) manifest_path: PathBuf,
    pub(crate) features: BTreeMap<String, Vec<String>>,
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

#[derive(Debug, Default, Deserialize)]
struct PackageMetadata {
    #[serde(default)]
    rikka: Option<Declared>,
}

#[derive(Clone, Debug, Default, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub(crate) struct Declared {
    #[serde(default)]
    pub(crate) inputs: Vec<String>,
    #[serde(default)]
    pub(crate) build_shards: Option<usize>,
    #[serde(default)]
    pub(crate) test: HashMap<String, DeclaredTest>,
}

#[derive(Clone, Debug, Default, Deserialize)]
pub(crate) struct DeclaredTest {
    #[serde(default)]
    pub(crate) inputs: Vec<String>,
}

impl Package {
    pub(crate) fn root(&self) -> Result<&Path> {
        self.manifest_path
            .parent()
            .with_context(|| format!("{} has no folder", self.manifest_path.display()))
    }

    pub(crate) fn declared(&self) -> Declared {
        self.metadata
            .as_ref()
            .and_then(|metadata| metadata.rikka.clone())
            .unwrap_or_default()
    }
}

#[derive(Deserialize)]
struct WorkspaceManifest {
    workspace: WorkspaceTable,
}

#[derive(Deserialize)]
struct WorkspaceTable {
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

pub(crate) fn lint_flags(workspace: &Path) -> Result<Vec<String>> {
    let path = workspace.join("Cargo.toml");
    let text = std::fs::read_to_string(&path)
        .with_context(|| format!("failed to read {}", path.display()))?;
    let manifest: WorkspaceManifest =
        toml::from_str(&text).with_context(|| format!("failed to parse {}", path.display()))?;
    let mut lints: Vec<(i32, String, String)> = manifest
        .workspace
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
    pub(crate) workspace: &'a Path,
}

impl Cargo<'_> {
    pub(crate) fn metadata(&self) -> Result<Metadata> {
        self.answer(&["metadata", "--format-version=1"])
    }

    pub(crate) fn unit_graph(&self, command: &[&str]) -> Result<UnitGraph> {
        let arguments: Vec<&str> = command
            .iter()
            .copied()
            .chain(["--unit-graph", "-Zunstable-options"])
            .collect();
        self.answer(&arguments)
    }

    fn answer<T: DeserializeOwned>(&self, arguments: &[&str]) -> Result<T> {
        let output = Command::new(self.toolchain.program("cargo"))
            .arg("--quiet")
            .args(arguments)
            .current_dir(self.workspace)
            .env("RUSTC", self.toolchain.program("rustc"))
            .stderr(Stdio::inherit())
            .output()
            .context("failed to start cargo")?;
        if !output.status.success() {
            bail!("cargo {} failed: {}", arguments[0], output.status);
        }
        serde_json::from_slice(&output.stdout)
            .with_context(|| format!("failed to read what cargo {} answered", arguments[0]))
    }
}
