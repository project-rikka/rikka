use std::ffi::OsStr;
use std::path::{Path, PathBuf};
use std::{fs, io};

use rikka_nt_abi::Guid;

use crate::license::{License, LicenseFile, Value};
use crate::results::Refusal;

const EXTENSION: &str = "xrm-ms";

/// What an identifier in a question or an answer means.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Application,
    Product,
    File,
    License,
    Key,
    Token,
}

/// How a product may be used.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Standing {
    /// Not at all, as nobody gave a key for it.
    Unlicensed,
    /// As one that is not activated, which it reminds of.
    NotActivated,
}

/// The licenses in a folder.
#[derive(Clone, Debug, Default)]
pub struct Store {
    files: Vec<LicenseFile>,
}

fn file_of(folder: &Path, id: Guid) -> PathBuf {
    folder.join(format!("{id}.{EXTENSION}"))
}

fn unwritable(error: io::Error) -> Refusal {
    tracing::warn!(%error, "failed to change store of licenses");
    Refusal::Unwritable
}

fn distinct(ids: impl Iterator<Item = Guid>) -> Vec<Guid> {
    let mut all = Vec::new();
    for id in ids {
        if !all.contains(&id) {
            all.push(id);
        }
    }
    all
}

impl Store {
    /// Reads the licenses in a folder, which need not exist.
    ///
    /// # Errors
    ///
    /// Fails when the folder cannot be read. Files that are not understood are
    /// left out.
    pub fn open(folder: &Path) -> io::Result<Self> {
        let entries = match fs::read_dir(folder) {
            Ok(entries) => entries,
            Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(Self::default()),
            Err(error) => return Err(error),
        };
        let mut paths = entries
            .map(|entry| entry.map(|entry| entry.path()))
            .collect::<io::Result<Vec<_>>>()?;
        paths.retain(|path| path.extension() == Some(OsStr::new(EXTENSION)));
        paths.sort();
        let mut files = Vec::new();
        for path in paths {
            match LicenseFile::read(&fs::read(&path)?) {
                Ok(file) => files.push(file),
                Err(refusal) => {
                    tracing::warn!(path = %path.display(), ?refusal, "unreadable license");
                }
            }
        }
        Ok(Self { files })
    }

    /// Keeps the licenses of a file in a folder. A file that is already there
    /// stays as it is.
    ///
    /// # Errors
    ///
    /// Fails when there are no licenses in it or the folder cannot be written.
    pub fn install(folder: &Path, bytes: &[u8]) -> Result<Guid, Refusal> {
        let file = LicenseFile::read(bytes)?;
        fs::create_dir_all(folder).map_err(unwritable)?;
        rikka_fs::replace(file_of(folder, file.id), bytes).map_err(unwritable)?;
        Ok(file.id)
    }

    /// Forgets a file.
    ///
    /// # Errors
    ///
    /// Fails when there is no such file or the folder cannot be written.
    pub fn uninstall(folder: &Path, id: Guid) -> Result<(), Refusal> {
        fs::remove_file(file_of(folder, id)).map_err(|error| match error.kind() {
            io::ErrorKind::NotFound => Refusal::NotStored,
            _ => unwritable(error),
        })
    }

    /// The bytes of a file as they were handed over.
    ///
    /// # Errors
    ///
    /// Fails when there is no such file.
    pub fn bytes_of(folder: &Path, id: Guid) -> Result<Vec<u8>, Refusal> {
        fs::read(file_of(folder, id)).map_err(|_| Refusal::NotStored)
    }

    fn all(&self) -> impl Iterator<Item = (Guid, &License)> {
        let files = self.files.iter();
        files.flat_map(|file| file.licenses.iter().map(|license| (file.id, license)))
    }

    fn of_product(&self, product: Guid) -> impl Iterator<Item = &License> {
        self.all()
            .map(|(_, license)| license)
            .filter(move |license| license.product == Some(product))
    }

    fn edition_of(&self, product: Guid) -> Option<&str> {
        self.information(product, "Family")?.text()
    }

    /// The identifiers of one kind that belong to one of another, or all when
    /// that is left out or of the same kind.
    ///
    /// # Errors
    ///
    /// Fails when there are none or nobody can tell.
    pub fn related(&self, of: Kind, id: Option<Guid>, wanted: Kind) -> Result<Vec<Guid>, Refusal> {
        if of == Kind::License && matches!(wanted, Kind::Application | Kind::Product) {
            return Err(Refusal::NotSupported);
        }
        let id = id.filter(|_| of != wanted);
        let edition = id
            .filter(|_| of == Kind::Product)
            .and_then(|product| self.edition_of(product));
        let belongs = |(file, license): &(Guid, &License)| match (of, id) {
            (_, None) => true,
            (Kind::Application, id) => license.application == id,
            (Kind::Product, id) => {
                license.product == id || edition.is_some() && license.edition.as_deref() == edition
            }
            (Kind::File, Some(id)) => *file == id,
            (Kind::License, Some(id)) => license.id == id,
            (Kind::Key | Kind::Token, Some(_)) => false,
        };
        let found = self.all().filter(belongs);
        let ids = distinct(found.filter_map(|(file, license)| match wanted {
            Kind::Application => license.application,
            Kind::Product => license.product,
            Kind::File => Some(file),
            Kind::License => Some(license.id),
            Kind::Key | Kind::Token => None,
        }));
        if ids.is_empty() {
            return Err(Refusal::NoSuchValue);
        }
        Ok(ids)
    }

    /// The license of an identifier.
    #[must_use]
    pub fn license(&self, id: Guid) -> Option<&License> {
        self.all()
            .map(|(_, license)| license)
            .find(|license| license.id == id)
    }

    /// The products of an application, or of all.
    #[must_use]
    pub fn products(&self, application: Option<Guid>) -> Vec<Guid> {
        let licenses = self.all().map(|(_, license)| license);
        let of_application = licenses
            .filter(|license| application.is_none() || license.application == application)
            .filter_map(|license| license.product);
        distinct(of_application)
    }

    /// What the licenses of a product tell about it.
    #[must_use]
    pub fn information(&self, product: Guid, name: &str) -> Option<&Value> {
        let name = match name {
            "Name" => "productName",
            "Description" => "productDescription",
            "Author" => "productAuthor",
            name => name,
        };
        self.of_product(product)
            .find_map(|license| license.information(name))
    }

    /// What the licenses of a product and of its edition have it do.
    #[must_use]
    pub fn policy(&self, product: Guid, name: &str) -> Option<&Value> {
        let edition = self.edition_of(product);
        let of_edition = self
            .all()
            .map(|(_, license)| license)
            .filter(|license| edition.is_some() && license.edition.as_deref() == edition);
        self.of_product(product)
            .chain(of_edition)
            .filter_map(|license| Some((license.priority, license.policy(name)?)))
            .max_by_key(|(priority, _)| *priority)
            .map(|(_, value)| value)
    }

    /// How a product may be used. What its vendor lets run for a while before
    /// it is activated can only remind of that here, as if that time was over.
    #[must_use]
    pub fn standing(&self, product: Guid) -> Standing {
        let text = |name| self.information(product, name).and_then(Value::text);
        let can_remind = text("EnableNotificationMode") == Some("1");
        let is_for_start = text("UXDifferentiator").is_some_and(|name| name.ends_with("(Grace)"));
        if can_remind && is_for_start {
            Standing::NotActivated
        } else {
            Standing::Unlicensed
        }
    }
}
