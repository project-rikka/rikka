use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use anyhow::{Context, Result, bail};
use memchr::memmem;

use crate::bazel::{self, Profile};
use crate::components::COMPONENTS;
use crate::dist::about;
use crate::dist::release::{Asset, Entry, Fragment, Link, write_json};
use crate::dist::store::{self, Stored};
use crate::release::Version;
use crate::shipped::{Component, Contents, PORTALS, Provision, SHARED, Shared};
use crate::{host, nix, tree};

const PREFIX: &str = "@out@";

const STORE: &[u8] = b"/nix/store/";
const STORE_HASH_LENGTH: usize = 32;
const NIX_BASE32: &[u8] = b"0123456789abcdfghijklmnpqrsvwxyz";

const STAGE: &str = ".stage";

const PORTABLE: &str = "portable";

pub(crate) const FILE_PREFIX: &str = "rikka-";

#[derive(Debug, Default)]
pub(crate) struct Distribution {
    pub(crate) fragments: Vec<Fragment>,
    pub(crate) sources: BTreeMap<String, PathBuf>,
}

impl Distribution {
    fn add_source(&mut self, pin: &str, path: &Path) -> Result<()> {
        if let Some(present) = self.sources.insert(pin.to_owned(), path.to_owned()) {
            bail!(
                "the pin {pin} names both {} and {}",
                present.display(),
                path.display()
            );
        }
        Ok(())
    }
}

struct Builder<'a> {
    workspace: &'a Path,
    version: Version,
    settings: [String; 1],
    built: bazel::BuildOutput,
    revision: String,
    stage: PathBuf,
    out: &'a Path,
    assets: BTreeMap<&'static str, Stored>,
    distribution: Distribution,
}

pub(crate) fn find(id: &str) -> Result<&'static Component> {
    COMPONENTS
        .iter()
        .find(|component| component.id == id)
        .with_context(|| {
            let ids: Vec<&str> = COMPONENTS.iter().map(|component| component.id).collect();
            format!(
                "unknown component `{id}`; expected one of {}",
                ids.join(", ")
            )
        })
}

pub(crate) fn build(
    workspace: &Path,
    components: &[&'static Component],
    version: Version,
    out: &Path,
) -> Result<Distribution> {
    let parts: Vec<Contents> = components
        .iter()
        .flat_map(|component| component.contents())
        .collect();
    let settings = [bazel::version_setting(version)];
    let mut builder = Builder {
        workspace,
        version,
        built: bazel::build_with(workspace, Profile::Dist, &settings, tree::targets(&parts))?,
        settings,
        revision: revision(workspace)?,
        stage: out.join(STAGE),
        out,
        assets: BTreeMap::new(),
        distribution: Distribution::default(),
    };
    for component in components {
        host::reset_dir(&builder.stage)?;
        builder.component(component)?;
    }
    host::remove(&builder.stage)?;
    Ok(builder.distribution)
}

fn portable_name(stem: &str) -> String {
    format!("{FILE_PREFIX}{stem}-{PORTABLE}")
}

impl Builder<'_> {
    fn component(&mut self, component: &'static Component) -> Result<()> {
        let tree = self.stage.join(component.id);
        let laid = tree::lay(
            self.workspace,
            &self.built,
            &component.contents(),
            Path::new(PREFIX),
            &tree,
        )?;
        refuse_store_paths(laid.files().map(Path::to_path_buf))?;

        let mut links = BTreeMap::new();
        for shared in used(self.workspace, component)? {
            let link = match shared.provision {
                Provision::Flake => Link::Flake(shared.name.to_owned()),
                Provision::Asset => self.asset(shared, |builder| builder.supplied(shared))?,
                Provision::Built { package, .. } => {
                    self.asset(shared, |builder| builder.packaged(package))?
                }
            };
            links.insert(shared.into.to_owned(), link);
        }

        let name = portable_name(&format!("{}-{}", component.id, self.version));
        let stored = store::add(&tree, &name, self.out)?;
        self.distribution.add_source(component.id, &stored.path)?;
        let described = about::describe(self.workspace, component)?;
        let entry = Entry {
            name: described.name,
            summary: described.summary,
            offer: component.offer,
            version: self.version.to_string(),
            revision: self.revision.clone(),
            pam: component
                .pam
                .iter()
                .map(|&service| service.to_owned())
                .collect(),
            portal: component
                .contents()
                .iter()
                .any(|contents| contents.data.iter().any(|data| data.into == PORTALS)),
            templates: relative(&tree, &laid.templates)?,
            links,
            source: stored.artifact,
        };
        let fragment = Fragment {
            id: component.id.to_owned(),
            entry,
        };
        write_json(&self.out.join(format!("{}.json", fragment.id)), &fragment)?;
        println!(
            "stored {} {} as {}",
            component.id,
            self.version,
            stored.path.display()
        );
        self.distribution.fragments.push(fragment);
        Ok(())
    }

    fn asset(
        &mut self,
        shared: &'static Shared,
        folder: impl FnOnce(&Self) -> Result<PathBuf>,
    ) -> Result<Link> {
        let stored = match self.assets.get(shared.name) {
            Some(stored) => stored.clone(),
            None => {
                let folder = folder(self)?;
                refuse_store_paths(entries_under(&folder)?)?;
                let stored = store::add(&folder, &portable_name(shared.name), self.out)?;
                self.distribution.add_source(shared.name, &stored.path)?;
                self.assets.insert(shared.name, stored.clone());
                stored
            }
        };
        Ok(Link::Asset(Asset {
            id: shared.name.to_owned(),
            source: stored.artifact,
        }))
    }

    fn supplied(&self, shared: &Shared) -> Result<PathBuf> {
        let folder = self.stage.join(shared.name);
        let trees = nix::shipped(self.workspace, &[shared.name])?;
        let tree = trees
            .get(shared.name)
            .context("the supplied tree was realised")?;
        for source in tree::listed(tree)? {
            let name = source.file_name().context("listed files have names")?;
            host::copy(&source, &folder.join(name))?;
        }
        Ok(folder)
    }

    fn packaged(&self, package: &str) -> Result<PathBuf> {
        let built = bazel::build_with(self.workspace, Profile::Dist, &self.settings, [package])?;
        Ok(built.only(package)?.to_owned())
    }
}

fn names_store_path(finder: &memmem::Finder, bytes: &[u8]) -> bool {
    finder.find_iter(bytes).any(|at| {
        let rest = &bytes[at + STORE.len()..];
        rest.len() > STORE_HASH_LENGTH
            && rest[..STORE_HASH_LENGTH]
                .iter()
                .all(|byte| NIX_BASE32.contains(byte))
            && rest[STORE_HASH_LENGTH] == b'-'
    })
}

fn refuse_store_paths(files: impl IntoIterator<Item = PathBuf>) -> Result<()> {
    let finder = memmem::Finder::new(STORE);
    let mut found = Vec::new();
    for file in files {
        let metadata = std::fs::symlink_metadata(&file)
            .with_context(|| format!("failed to inspect {}", file.display()))?;
        let bytes = if metadata.is_symlink() {
            std::fs::read_link(&file)
                .with_context(|| format!("failed to read the link {}", file.display()))?
                .into_os_string()
                .into_encoded_bytes()
        } else {
            std::fs::read(&file).with_context(|| format!("failed to read {}", file.display()))?
        };
        if names_store_path(&finder, &bytes) {
            found.push(file.display().to_string());
        }
    }
    if !found.is_empty() {
        bail!(
            "distributed files must not name the Nix store, but these do:\n  {}",
            found.join("\n  ")
        );
    }
    Ok(())
}

fn entries_under(root: &Path) -> Result<Vec<PathBuf>> {
    let mut entries = Vec::new();
    let mut folders = vec![root.to_path_buf()];
    while let Some(folder) = folders.pop() {
        let listing = std::fs::read_dir(&folder)
            .with_context(|| format!("failed to read {}", folder.display()))?;
        for entry in listing {
            let entry = entry.with_context(|| format!("failed to read {}", folder.display()))?;
            let kind = entry
                .file_type()
                .with_context(|| format!("failed to inspect {}", entry.path().display()))?;
            if kind.is_dir() {
                folders.push(entry.path());
            } else {
                entries.push(entry.path());
            }
        }
    }
    entries.sort();
    Ok(entries)
}

fn used(workspace: &Path, component: &Component) -> Result<Vec<&'static Shared>> {
    let targets: Vec<&str> = component
        .contents()
        .iter()
        .flat_map(|contents| {
            contents
                .programs
                .iter()
                .map(|program| program.target)
                .chain(contents.libraries.iter().map(|library| library.target))
        })
        .collect();
    let mut used = Vec::new();
    for shared in SHARED {
        if bazel::depends_on(workspace, targets.iter().copied(), shared.library)? {
            used.push(shared);
        }
    }
    Ok(used)
}

fn relative(root: &Path, files: &[PathBuf]) -> Result<Vec<String>> {
    files
        .iter()
        .map(|file| {
            file.strip_prefix(root)
                .map(|path| path.to_string_lossy().into_owned())
                .with_context(|| format!("{} lies outside {}", file.display(), root.display()))
        })
        .collect()
}

fn revision(workspace: &Path) -> Result<String> {
    let mut command = host::clean_command(&host::require("git")?);
    command.current_dir(workspace).args(["rev-parse", "HEAD"]);
    Ok(host::output(&mut command)?.trim().to_owned())
}
