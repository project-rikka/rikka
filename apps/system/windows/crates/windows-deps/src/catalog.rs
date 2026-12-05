use std::collections::HashSet;

use windows_prefix::Prefix;
use windows_registry::KeyPath;

use crate::dependency::{Dependency, Executable, Folder, Step};
use crate::error::{Error, Result};
use crate::record::{self, Installed};
use crate::table::DEPENDENCIES;

const SHA256_DIGITS: usize = 64;

static STANDARD: Catalog = Catalog {
    dependencies: DEPENDENCIES,
};

#[derive(Clone, Copy, Debug, PartialEq, Eq, thiserror::Error)]
pub enum Defect {
    #[error("the id is used twice")]
    DuplicateId,
    #[error("it names unknown dependency `{0}`")]
    UnknownReference(&'static str),
    #[error("`{0}` is not a 64-digit lowercase sha256")]
    InvalidChecksum(&'static str),
    #[error("`{0}` is not an http or https url")]
    InvalidUrl(&'static str),
    #[error("`{0}` is not a plain file name")]
    InvalidFileName(&'static str),
    #[error("`{0}` is downloaded twice")]
    DuplicateDownload(&'static str),
    #[error("`{0}` is used before it is downloaded")]
    NotDownloaded(&'static str),
    #[error("`{0}` is run before it is extracted")]
    NotExtracted(&'static str),
    #[error("an extraction lists no members")]
    NoMembers,
    #[error("`{0}` is not a folder inside drive C")]
    InvalidFolder(&'static str),
    #[error("`{0}` is not a registry key")]
    InvalidKey(&'static str),
    #[error("fonts are registered before any are extracted")]
    NoFonts,
    #[error("windows versions are nested")]
    NestedWindows,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Catalog {
    dependencies: &'static [Dependency],
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Plan {
    dependencies: Vec<&'static Dependency>,
}

impl Plan {
    #[must_use]
    pub fn dependencies(&self) -> &[&'static Dependency] {
        &self.dependencies
    }

    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.dependencies.is_empty()
    }

    #[must_use]
    pub fn download_size(&self) -> u64 {
        let mut seen = HashSet::new();
        self.dependencies
            .iter()
            .flat_map(|dependency| flatten(dependency.steps))
            .filter_map(|step| match step {
                Step::Download(download) if seen.insert(download.sha256) => Some(download.size),
                _ => None,
            })
            .sum()
    }
}

impl Catalog {
    #[must_use]
    pub fn standard() -> &'static Catalog {
        &STANDARD
    }

    pub fn new(dependencies: &'static [Dependency]) -> Result<Catalog> {
        let catalog = Catalog { dependencies };
        catalog.validate()?;
        Ok(catalog)
    }

    #[must_use]
    pub fn dependencies(&self) -> &'static [Dependency] {
        self.dependencies
    }

    #[must_use]
    pub fn get(&self, id: &str) -> Option<&'static Dependency> {
        self.dependencies
            .iter()
            .find(|dependency| dependency.id == id)
    }

    pub fn validate(&self) -> Result<()> {
        let mut ids = HashSet::new();
        for dependency in self.dependencies {
            let invalid = |defect| Error::InvalidCatalog {
                dependency: dependency.id,
                defect,
            };
            if !ids.insert(dependency.id) {
                return Err(invalid(Defect::DuplicateId));
            }
            for &reference in dependency.requires.iter().chain(dependency.conflicts) {
                if self.get(reference).is_none() {
                    return Err(invalid(Defect::UnknownReference(reference)));
                }
            }
            validate_steps(dependency.steps).map_err(invalid)?;
        }
        for dependency in self.dependencies {
            self.order(
                dependency,
                &Installed::default(),
                &mut Vec::new(),
                &mut Vec::new(),
            )?;
        }
        Ok(())
    }

    pub fn plan(&self, prefix: &Prefix, wanted: &[&str]) -> Result<Plan> {
        self.resolve(&record::installed(prefix)?, wanted)
    }

    pub fn resolve(&self, installed: &Installed, wanted: &[&str]) -> Result<Plan> {
        let mut ordered = Vec::new();
        for id in wanted {
            let dependency = self
                .get(id)
                .ok_or_else(|| Error::UnknownDependency((*id).to_owned()))?;
            self.order(dependency, installed, &mut Vec::new(), &mut ordered)?;
        }
        for (index, dependency) in ordered.iter().enumerate() {
            let others = installed
                .iter()
                .filter_map(|(id, _)| self.get(id))
                .chain(ordered[..index].iter().copied());
            for other in others {
                if dependency.conflicts.contains(&other.id)
                    || other.conflicts.contains(&dependency.id)
                {
                    return Err(Error::Conflict {
                        dependency: dependency.id,
                        conflicting: other.id,
                    });
                }
            }
        }
        Ok(Plan {
            dependencies: ordered,
        })
    }

    fn order(
        &self,
        dependency: &'static Dependency,
        installed: &Installed,
        visiting: &mut Vec<&'static str>,
        ordered: &mut Vec<&'static Dependency>,
    ) -> Result<()> {
        if installed.contains(dependency.id) || ordered.iter().any(|done| done.id == dependency.id)
        {
            return Ok(());
        }
        if visiting.contains(&dependency.id) {
            return Err(Error::Cycle(dependency.id));
        }
        visiting.push(dependency.id);
        for required in dependency.requires {
            let required = self
                .get(required)
                .ok_or_else(|| Error::UnknownDependency((*required).to_owned()))?;
            self.order(required, installed, visiting, ordered)?;
        }
        visiting.pop();
        ordered.push(dependency);
        Ok(())
    }
}

pub(crate) fn flatten(steps: &'static [Step]) -> impl Iterator<Item = &'static Step> {
    steps.iter().flat_map(|step| match step {
        Step::AsWindows { steps, .. } => steps.iter().collect::<Vec<_>>(),
        step => vec![step],
    })
}

fn validate_steps(steps: &'static [Step]) -> Result<(), Defect> {
    let mut downloaded = HashSet::new();
    let mut extracted = HashSet::new();
    let mut fonts = false;
    for step in steps {
        if let Step::AsWindows { steps, .. } = step
            && steps
                .iter()
                .any(|inner| matches!(inner, Step::AsWindows { .. }))
        {
            return Err(Defect::NestedWindows);
        }
    }
    for step in flatten(steps) {
        match step {
            Step::Download(download) => {
                if download.sha256.len() != SHA256_DIGITS
                    || !download
                        .sha256
                        .bytes()
                        .all(|byte| byte.is_ascii_digit() || (b'a'..=b'f').contains(&byte))
                {
                    return Err(Defect::InvalidChecksum(download.sha256));
                }
                if !(download.url.starts_with("https://") || download.url.starts_with("http://")) {
                    return Err(Defect::InvalidUrl(download.url));
                }
                check_file_name(download.file_name)?;
                if !downloaded.insert(download.file_name) {
                    return Err(Defect::DuplicateDownload(download.file_name));
                }
            }
            Step::RunInstaller(installer) => match installer.program {
                Executable::Downloaded(file) if !downloaded.contains(file) => {
                    return Err(Defect::NotDownloaded(file));
                }
                Executable::Extracted(file) if !extracted.contains(&file.to_lowercase()) => {
                    return Err(Defect::NotExtracted(file));
                }
                _ => {}
            },
            Step::Extract(extract) => {
                let file = extract.from.file();
                if !downloaded.contains(file) {
                    return Err(Defect::NotDownloaded(file));
                }
                if extract.members.is_empty() {
                    return Err(Defect::NoMembers);
                }
                for member in extract.members {
                    if let Some(name) = member.rename {
                        check_file_name(name)?;
                    }
                    if extract.into == Folder::Work {
                        extracted.insert(member.rename.unwrap_or(member.pattern).to_lowercase());
                    }
                }
                check_folder(extract.into)?;
                fonts |= extract.into == Folder::Fonts;
            }
            Step::Registry(values) => {
                for value in *values {
                    if KeyPath::parse(value.key).is_err() {
                        return Err(Defect::InvalidKey(value.key));
                    }
                }
            }
            Step::RegisterFonts if !fonts => return Err(Defect::NoFonts),
            Step::Register(register) => {
                for dll in register.dlls {
                    check_file_name(dll)?;
                }
            }
            Step::RemoveFiles { folder, files } => {
                check_folder(*folder)?;
                for file in *files {
                    check_file_name(file)?;
                }
            }
            _ => {}
        }
    }
    Ok(())
}

fn check_folder(folder: Folder) -> Result<(), Defect> {
    match folder {
        Folder::DriveC(path)
            if path.starts_with(['/', '\\'])
                || path.split(['/', '\\']).any(|part| part == "..") =>
        {
            Err(Defect::InvalidFolder(path))
        }
        _ => Ok(()),
    }
}

fn check_file_name(name: &'static str) -> Result<(), Defect> {
    if name.is_empty() || name.contains(['/', '\\']) || name == "." || name == ".." {
        Err(Defect::InvalidFileName(name))
    } else {
        Ok(())
    }
}
