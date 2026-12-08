use std::fs::File;
use std::io;
use std::path::{Path, PathBuf};
use std::sync::OnceLock;
use std::time::SystemTime;

use rikka_encoding::Encoding;
use rikka_file_admin_protocol::{
    EntryRecord, INTERFACE, OBJECT, Refusal, SERVICE, SESSION_INTERFACE, TimeRecord,
    path_from_bytes, path_to_bytes,
};
use rikka_file_operations::{Entry, Result};
use rikka_text_file::{Stamp, TextFile};
use zbus::blocking::fdo::DBusProxy;
use zbus::blocking::{Connection, Proxy};
use zbus::zvariant::{OwnedFd, OwnedObjectPath};

use crate::draft::Draft;
use crate::error::Error;

#[derive(Debug)]
pub struct Admin {
    session: Proxy<'static>,
}

impl Admin {
    #[must_use]
    pub fn is_available() -> bool {
        static AVAILABLE: OnceLock<bool> = OnceLock::new();
        *AVAILABLE.get_or_init(|| match activatable() {
            Ok(available) => available,
            Err(error) => {
                tracing::warn!(%error, "failed to ask the system bus for {SERVICE}");
                false
            }
        })
    }

    #[must_use]
    pub fn can_lift(refusal: &io::Error) -> bool {
        refusal.kind() == io::ErrorKind::PermissionDenied && Admin::is_available()
    }

    pub fn open() -> std::result::Result<Admin, Error> {
        let unavailable = |error: zbus::Error| Error::Unavailable(error.to_string());
        let connection = Connection::system().map_err(unavailable)?;
        let root = Proxy::new(&connection, SERVICE, OBJECT, INTERFACE).map_err(unavailable)?;
        let path: OwnedObjectPath = root.call("Open", &()).map_err(Error::opening)?;
        let session = Proxy::new_owned(connection, SERVICE, path, SESSION_INTERFACE)
            .map_err(|error| Error::Failed(error.to_string()))?;
        Ok(Admin { session })
    }

    pub fn open_file(&self, path: &Path) -> io::Result<File> {
        let fd: OwnedFd = self
            .session
            .call("Read", &(path_to_bytes(path),))
            .map_err(|error| io::Error::from(Refusal::from(error)))?;
        Ok(File::from(std::os::fd::OwnedFd::from(fd)))
    }

    pub fn replace(&self, path: &Path) -> io::Result<Draft> {
        self.stage(path, true)
    }

    pub fn read_text(
        &self,
        path: &Path,
        declared: Option<&'static Encoding>,
    ) -> io::Result<TextFile> {
        TextFile::from_file(self.open_file(path)?, declared)
    }

    pub fn write_text(&self, path: &Path, bytes: &[u8]) -> io::Result<Stamp> {
        let mut draft = self.replace(path)?;
        let stamp = TextFile::write_into(&mut draft, bytes)?;
        draft.commit()?;
        Ok(stamp)
    }

    pub(crate) fn stage(&self, path: &Path, synced: bool) -> io::Result<Draft> {
        let (fd, token): (OwnedFd, u64) = self
            .session
            .call("Stage", &(path_to_bytes(path), synced))
            .map_err(|error| io::Error::from(Refusal::from(error)))?;
        Ok(Draft::new(
            File::from(std::os::fd::OwnedFd::from(fd)),
            token,
            self.session.clone(),
        ))
    }

    pub fn create_file(&self, at: &Path) -> Result<(), PathBuf> {
        self.call(at, "CreateFile", &(path_to_bytes(at),))
    }

    pub fn rename(&self, at: &Path, name: &str) -> Result<PathBuf, PathBuf> {
        let renamed = at.parent().map(|parent| parent.join(name));
        match self.session.call("Rename", &(path_to_bytes(at), name)) {
            Ok(bytes) => Ok(path_from_bytes(bytes)),
            Err(error) => Err(match (Refusal::from(error), renamed) {
                (refusal @ Refusal::Exists(_), Some(renamed)) => refusal.located(renamed),
                (refusal, _) => refusal.located(at.to_path_buf()),
            }),
        }
    }

    pub fn set_metadata(
        &self,
        at: &Path,
        mode: u32,
        modified: Option<SystemTime>,
    ) -> Result<(), PathBuf> {
        self.call(
            at,
            "SetMetadata",
            &(path_to_bytes(at), mode, TimeRecord::from(modified)),
        )
    }

    pub(crate) fn stat(&self, at: &Path) -> Result<Entry, PathBuf> {
        let record: EntryRecord = self.call(at, "Stat", &(path_to_bytes(at),))?;
        Ok(Entry::from(record))
    }

    pub(crate) fn list(&self, at: &Path) -> Result<Vec<Entry>, PathBuf> {
        let records: Vec<EntryRecord> = self.call(at, "List", &(path_to_bytes(at),))?;
        Ok(records.into_iter().map(Entry::from).collect())
    }

    pub(crate) fn call<B, R>(&self, at: &Path, method: &str, body: &B) -> Result<R, PathBuf>
    where
        B: serde::Serialize + zbus::zvariant::DynamicType,
        R: for<'d> zbus::zvariant::DynamicDeserialize<'d>,
    {
        self.session
            .call(method, body)
            .map_err(|error| Refusal::from(error).located(at.to_path_buf()))
    }
}

impl Drop for Admin {
    fn drop(&mut self) {
        if let Err(error) = self.session.call_noreply("Close", &()) {
            tracing::warn!(%error, "failed to close the administrator session");
        }
    }
}

fn activatable() -> zbus::Result<bool> {
    let connection = Connection::system()?;
    let names = DBusProxy::new(&connection)?.list_activatable_names()?;
    Ok(names.iter().any(|name| name.as_str() == SERVICE))
}
