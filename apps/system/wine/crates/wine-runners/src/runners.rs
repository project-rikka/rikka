use std::ffi::OsStr;
use std::path::{Path, PathBuf};

use rikka_file_format::JsonFormat;
use rikka_net::CancelToken;
use wine_install::{Installer, Progress};
use wine_runtime::RuntimeId;

use crate::error::{Error, Result};
use crate::release::Release;
use crate::runner::{Capabilities, Origin, Record, Requirement, Runner};
use crate::source::Source;

const RECORD: &str = "rikka-runner.json";
const FORMAT: JsonFormat = JsonFormat::new("rikka-wine-runner");
const TOOL_MANIFEST: &str = "toolmanifest.vdf";
const COMPATIBILITY_TOOL: &str = "compatibilitytool.vdf";
const PROTON_LAYER: &str = "proton";

#[derive(Clone, Debug)]
pub struct Runners {
    root: PathBuf,
    steam: Vec<PathBuf>,
    installer: Installer,
}

impl Runners {
    #[must_use]
    pub fn new(root: impl Into<PathBuf>, steam: Vec<PathBuf>, installer: Installer) -> Runners {
        Runners {
            root: root.into(),
            steam,
            installer,
        }
    }

    #[must_use]
    pub fn list(&self) -> Vec<Runner> {
        let mut found: Vec<Runner> = scan(&self.root, Origin::Managed);
        for folder in &self.steam {
            for runner in scan(folder, Origin::Steam) {
                if !found.iter().any(|known| known.name == runner.name) {
                    found.push(runner);
                }
            }
        }
        found.sort_by(|a, b| {
            b.published
                .cmp(&a.published)
                .then_with(|| rikka_format::natural_cmp(&b.name, &a.name))
        });
        found
    }

    #[must_use]
    pub fn find(&self, name: &str) -> Option<Runner> {
        let single = Path::new(name)
            .file_name()
            .is_some_and(|file| file == OsStr::new(name));
        if !single || name.starts_with('.') {
            return None;
        }
        read(&self.root.join(name), Origin::Managed).or_else(|| {
            self.steam
                .iter()
                .find_map(|folder| read(&folder.join(name), Origin::Steam))
        })
    }

    pub async fn install(
        &self,
        release: &Release,
        cancel: CancelToken,
        progress: impl Fn(Progress) + Send + Sync + 'static,
    ) -> Result<Runner> {
        let path = self.root.join(&release.tag);
        self.installer
            .install(&release.package, &path, holds_proton, cancel, progress)
            .await?;
        FORMAT.save(
            path.join(RECORD),
            &Record {
                source: release.source,
                tag: release.tag.clone(),
                published: release.published.clone(),
            },
        )?;
        read(&path, Origin::Managed).ok_or_else(|| {
            Error::Install(wine_install::Error::Layout {
                name: release.tag.clone(),
            })
        })
    }

    pub fn remove(&self, runner: &Runner) -> Result<()> {
        if runner.origin != Origin::Managed || !runner.path.starts_with(&self.root) {
            return Err(Error::Foreign(runner.display_name.clone()));
        }
        std::fs::remove_dir_all(&runner.path).map_err(|source| Error::Remove {
            name: runner.display_name.clone(),
            source,
        })
    }
}

fn holds_proton(root: &Path) -> bool {
    root.join(TOOL_MANIFEST).is_file() && root.join("proton").is_file()
}

fn scan(folder: &Path, origin: Origin) -> Vec<Runner> {
    let Ok(entries) = std::fs::read_dir(folder) else {
        return Vec::new();
    };
    entries
        .filter_map(|entry| {
            let entry = entry.ok()?;
            let name = entry.file_name().to_string_lossy().into_owned();
            if name.starts_with('.') {
                return None;
            }
            read(&entry.path(), origin)
        })
        .collect()
}

fn read(path: &Path, origin: Origin) -> Option<Runner> {
    let manifest_text = std::fs::read_to_string(path.join(TOOL_MANIFEST)).ok()?;
    let manifest = wine_vdf::parse(&manifest_text)
        .inspect_err(|error| tracing::debug!("skipping {}: {error}", path.display()))
        .ok()?;
    let manifest = manifest.section("manifest")?;
    if manifest
        .text("compatmanager_layer_name")
        .is_some_and(|layer| layer != PROTON_LAYER)
    {
        return None;
    }
    let commandline = manifest.text("commandline")?.to_owned();
    let requirement = match manifest.text("require_tool_appid") {
        None => Requirement::Host,
        Some(app_id) => match RuntimeId::from_app_id(app_id) {
            Some(runtime) => Requirement::Runtime(runtime),
            None => Requirement::Unsupported(app_id.to_owned()),
        },
    };
    let name = path.file_name()?.to_string_lossy().into_owned();
    let record: Option<Record> = FORMAT.load(path.join(RECORD)).ok();
    let display_name = std::fs::read_to_string(path.join(COMPATIBILITY_TOOL))
        .ok()
        .and_then(|text| wine_vdf::parse(&text).ok())
        .and_then(|root| {
            let tools = root
                .section("compatibilitytools")?
                .section("compat_tools")?;
            let (_, tool) = tools.sections().next()?;
            tool.text("display_name").map(str::to_owned)
        })
        .unwrap_or_else(|| name.clone());
    Some(Runner {
        source: record
            .as_ref()
            .map(|record| record.source)
            .or_else(|| Source::from_folder(&name)),
        published: record.and_then(|record| record.published),
        display_name,
        capabilities: Capabilities::probe(path),
        path: path.to_path_buf(),
        origin,
        commandline,
        requirement,
        name,
    })
}
