use std::collections::HashMap;
use std::fs::File;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, Instant};

use files_format::FileSystem;
use rikka_bus::ManagedObjects;
use rikka_sync::Mutex;
use rustix::fs::OFlags;
use zbus::blocking::Connection;
use zbus::zvariant::{Fd, OwnedFd, OwnedObjectPath, Value};

use crate::disk::{Access, Attachment, DiskId, Survey};
use crate::error::Error;
use crate::following::{Cache, Following};
use crate::format::{Availability, FormatRequest, Target};
use crate::objects;
use crate::volume::VolumeId;

pub(crate) const SERVICE: &str = "org.freedesktop.UDisks2";
pub(crate) const ROOT: &str = "/org/freedesktop/UDisks2";
const PROBE_TIMEOUT: Duration = Duration::from_secs(10);
const PARTITION_START: u64 = 1024 * 1024;
const WHOLE_FREE_SPACE: u64 = 0;

type Options = HashMap<&'static str, Value<'static>>;

#[zbus::proxy(
    interface = "org.freedesktop.UDisks2.Filesystem",
    default_service = "org.freedesktop.UDisks2"
)]
trait Filesystem {
    fn mount(&self, options: HashMap<&str, Value<'_>>) -> zbus::Result<String>;
    fn unmount(&self, options: HashMap<&str, Value<'_>>) -> zbus::Result<()>;
}

#[zbus::proxy(
    interface = "org.freedesktop.UDisks2.Drive",
    default_service = "org.freedesktop.UDisks2"
)]
trait Drive {
    fn eject(&self, options: HashMap<&str, Value<'_>>) -> zbus::Result<()>;
    fn power_off(&self, options: HashMap<&str, Value<'_>>) -> zbus::Result<()>;
}

#[zbus::proxy(
    interface = "org.freedesktop.UDisks2.Encrypted",
    default_service = "org.freedesktop.UDisks2"
)]
trait Encrypted {
    fn unlock(
        &self,
        passphrase: &str,
        options: HashMap<&str, Value<'_>>,
    ) -> zbus::Result<OwnedObjectPath>;
    fn lock(&self, options: HashMap<&str, Value<'_>>) -> zbus::Result<()>;
}

#[zbus::proxy(
    interface = "org.freedesktop.UDisks2.Block",
    default_service = "org.freedesktop.UDisks2"
)]
trait Block {
    fn format(&self, kind: &str, options: HashMap<&str, Value<'_>>) -> zbus::Result<()>;
    fn open_device(&self, mode: &str, options: HashMap<&str, Value<'_>>) -> zbus::Result<OwnedFd>;
    fn rescan(&self, options: HashMap<&str, Value<'_>>) -> zbus::Result<()>;
}

#[zbus::proxy(
    interface = "org.freedesktop.UDisks2.PartitionTable",
    default_service = "org.freedesktop.UDisks2"
)]
trait PartitionTable {
    #[allow(clippy::too_many_arguments)]
    fn create_partition_and_format(
        &self,
        offset: u64,
        size: u64,
        kind: &str,
        name: &str,
        options: HashMap<&str, Value<'_>>,
        format_type: &str,
        format_options: HashMap<&str, Value<'_>>,
    ) -> zbus::Result<OwnedObjectPath>;
}

#[zbus::proxy(
    interface = "org.freedesktop.UDisks2.Manager",
    default_service = "org.freedesktop.UDisks2",
    default_path = "/org/freedesktop/UDisks2/Manager"
)]
trait Manager {
    fn loop_setup(
        &self,
        fd: Fd<'_>,
        options: HashMap<&str, Value<'_>>,
    ) -> zbus::Result<OwnedObjectPath>;
    fn can_format(&self, kind: &str) -> zbus::Result<(bool, String)>;
}

#[zbus::proxy(
    interface = "org.freedesktop.UDisks2.Loop",
    default_service = "org.freedesktop.UDisks2"
)]
trait Loop {
    fn delete(&self, options: HashMap<&str, Value<'_>>) -> zbus::Result<()>;
    fn set_autoclear(&self, value: bool, options: HashMap<&str, Value<'_>>) -> zbus::Result<()>;
}

#[derive(Debug)]
pub struct Drives {
    connection: Option<Connection>,
    cache: Arc<Cache>,
    formats: Mutex<HashMap<FileSystem, Availability>>,
    following: Option<Following>,
}

impl Drives {
    #[must_use]
    pub fn open(changed: impl Fn() + Send + 'static) -> Self {
        let connection = Connection::system()
            .inspect_err(|error| tracing::warn!(%error, "cannot reach the system bus"))
            .ok();
        let cache = Arc::new(Cache::default());
        let following = connection
            .as_ref()
            .and_then(|connection| Following::start(connection, Arc::clone(&cache), changed));
        Self {
            connection,
            cache,
            formats: Mutex::new(HashMap::new()),
            following,
        }
    }

    #[must_use]
    pub fn survey(&self) -> Survey {
        self.objects(objects::survey).unwrap_or_else(|_| Survey {
            volumes: crate::fallback::mounted(),
            ..Survey::default()
        })
    }

    pub fn mount(&self, id: &VolumeId, interactive: bool) -> Result<PathBuf, Error> {
        let filesystem = FilesystemProxyBlocking::builder(self.connection()?)
            .path(id.as_str())?
            .build()?;
        match filesystem.mount(authorization(interactive)) {
            Ok(at) => Ok(PathBuf::from(at)),
            Err(refusal) => match Error::from(refusal) {
                Error::AlreadyMounted => self
                    .wait_until(PROBE_TIMEOUT, |objects| {
                        objects::mounted_at(objects, id.as_str())
                    })?
                    .ok_or(Error::AlreadyMounted),
                other => Err(other),
            },
        }
    }

    pub fn unmount(&self, id: &VolumeId) -> Result<(), Error> {
        self.unmount_block(id.as_str())
    }

    pub fn eject(&self, id: &VolumeId) -> Result<(), Error> {
        if self.objects(|objects| objects::is_image(objects, id.as_str()))? {
            return self.detach_image(id);
        }
        let (mounted, drive) = self.objects(|objects| {
            let drive = objects::drive_path(objects, id.as_str());
            let ejectable = drive
                .as_deref()
                .is_some_and(|drive| objects::is_ejectable(objects, drive));
            (
                objects::mounted_at(objects, id.as_str()).is_some(),
                drive.map(|drive| (drive, ejectable)),
            )
        })?;
        if mounted {
            self.unmount(id)?;
        }
        self.eject_drive(drive)
    }

    pub fn eject_disk(&self, disk: &DiskId) -> Result<(), Error> {
        self.release(disk)?;
        let drive = self.objects(|objects| {
            let drive = objects::drive_path(objects, disk.as_str())?;
            let ejectable = objects::is_ejectable(objects, &drive);
            Some((drive, ejectable))
        })?;
        self.eject_drive(drive)
    }

    fn eject_drive(&self, drive: Option<(String, bool)>) -> Result<(), Error> {
        let Some((drive, ejectable)) = drive else {
            return Err(Error::NotSupported);
        };
        let proxy = DriveProxyBlocking::builder(self.connection()?)
            .path(drive.as_str())?
            .build()?;
        if ejectable {
            proxy.eject(authorization(true))?;
            return Ok(());
        }
        proxy.power_off(authorization(true))?;
        Ok(())
    }

    pub fn unlock(&self, id: &VolumeId, passphrase: &str) -> Result<VolumeId, Error> {
        let encrypted = EncryptedProxyBlocking::builder(self.connection()?)
            .path(id.as_str())?
            .build()?;
        let unlocked = encrypted.unlock(passphrase, authorization(true))?;
        Ok(VolumeId(unlocked.as_str().to_owned()))
    }

    pub fn lock(&self, id: &VolumeId) -> Result<(), Error> {
        let Some(backing) = self.objects(|objects| objects::backing_path(objects, id.as_str()))?
        else {
            return Err(Error::NotSupported);
        };
        self.lock_block(&backing)
    }

    pub fn can_format(&self, filesystem: FileSystem) -> Result<Availability, Error> {
        if let Some(known) = self.formats.lock().get(&filesystem) {
            return Ok(known.clone());
        }
        let manager = ManagerProxyBlocking::new(self.connection()?)?;
        let (ready, utility) = manager.can_format(filesystem.udisks_type())?;
        let availability = if ready {
            Availability::Ready
        } else {
            Availability::Missing { utility }
        };
        self.formats.lock().insert(filesystem, availability.clone());
        Ok(availability)
    }

    pub fn format(&self, request: &FormatRequest) -> Result<VolumeId, Error> {
        match &request.target {
            Target::Volume(id) => {
                let raw = self.objects(|objects| objects::raw_block(objects, id.as_str()))?;
                self.release_block(&raw)?;
                self.block(&raw)?.format(
                    request.filesystem.udisks_type(),
                    request.filesystem_options(request.erase),
                )?;
                Ok(VolumeId(raw))
            }
            Target::Disk { id, scheme } => {
                self.release(id)?;
                self.block(id.as_str())?
                    .format(scheme.udisks_type(), request.table_options())?;
                let table = PartitionTableProxyBlocking::builder(self.connection()?)
                    .path(id.as_str())?
                    .build()?;
                let created = table.create_partition_and_format(
                    PARTITION_START,
                    WHOLE_FREE_SPACE,
                    request.filesystem.partition_type(*scheme),
                    "",
                    Options::new(),
                    request.filesystem.udisks_type(),
                    request.filesystem_options(false),
                )?;
                Ok(VolumeId(created.as_str().to_owned()))
            }
        }
    }

    pub fn release(&self, disk: &DiskId) -> Result<(), Error> {
        self.release_block(disk.as_str())
    }

    pub fn open_device(&self, disk: &DiskId, access: Access) -> Result<File, Error> {
        let mode = match access {
            Access::Read => "r",
            Access::ReadWrite => "rw",
        };
        let flags = OFlags::EXCL | OFlags::CLOEXEC | OFlags::DIRECT;
        let flags = i32::try_from(flags.bits()).map_err(|_| Error::NotSupported)?;
        let fd = self
            .block(disk.as_str())?
            .open_device(mode, HashMap::from([("flags", Value::I32(flags))]))?;
        Ok(File::from(std::os::fd::OwnedFd::from(fd)))
    }

    pub fn rescan(&self, disk: &DiskId) -> Result<(), Error> {
        self.block(disk.as_str())?.rescan(Options::new())?;
        Ok(())
    }

    pub fn attach_image(&self, path: &Path) -> Result<Attachment, Error> {
        let file = File::open(path).map_err(|error| Error::Open {
            path: path.display().to_string(),
            message: error.to_string(),
        })?;
        let backing = std::fs::canonicalize(path).map_err(|error| Error::Open {
            path: path.display().to_string(),
            message: error.to_string(),
        })?;
        let current = self.objects(|objects| {
            objects::image_backed_by(objects, &backing, objects::current_uid())
        })?;
        if let Some(current) = current {
            return Ok(Attachment {
                volume: VolumeId(current),
                created: false,
            });
        }
        let manager = ManagerProxyBlocking::new(self.connection()?)?;
        let created = manager.loop_setup(
            Fd::from(&file),
            HashMap::from([
                ("read-only", Value::Bool(true)),
                ("no-part-scan", Value::Bool(true)),
            ]),
        )?;
        let id = VolumeId(created.as_str().to_owned());
        if let Err(error) = self.image(&id)?.set_autoclear(true, Options::new()) {
            tracing::warn!(%error, image = %path.display(), "failed to set loop autoclear");
        }
        match self.wait_until(PROBE_TIMEOUT, |objects| {
            objects::probed(objects, id.as_str())
        })? {
            Some(true) => Ok(Attachment {
                volume: id,
                created: true,
            }),
            Some(false) | None => {
                if let Err(error) = self.detach_image(&id) {
                    tracing::warn!(%error, "failed to detach unrecognized image");
                }
                Err(Error::Unrecognized)
            }
        }
    }

    pub fn detach_image(&self, id: &VolumeId) -> Result<(), Error> {
        let mounted = self.objects(|objects| objects::mounted_at(objects, id.as_str()))?;
        if mounted.is_some() {
            self.unmount(id)?;
        }
        match self.image(id)?.delete(Options::new()) {
            Ok(()) => Ok(()),
            Err(refusal) => match Error::from(refusal) {
                Error::Gone => Ok(()),
                other => Err(other),
            },
        }
    }

    pub fn label(&self, id: &VolumeId) -> Result<Option<String>, Error> {
        self.objects(|objects| objects::label_of(objects, id.as_str()))
    }

    fn release_block(&self, root: &str) -> Result<(), Error> {
        let release = self.objects(|objects| objects::release(objects, root))?;
        if release.system {
            return Err(Error::System);
        }
        for mounted in &release.mounted {
            self.unmount_block(mounted)?;
        }
        for backing in &release.unlocked {
            self.lock_block(backing)?;
        }
        Ok(())
    }

    fn unmount_block(&self, path: &str) -> Result<(), Error> {
        let filesystem = FilesystemProxyBlocking::builder(self.connection()?)
            .path(path)?
            .build()?;
        match filesystem.unmount(authorization(true)) {
            Ok(()) => Ok(()),
            Err(refusal) => match Error::from(refusal) {
                Error::NotMounted => Ok(()),
                other => Err(other),
            },
        }
    }

    fn lock_block(&self, backing: &str) -> Result<(), Error> {
        let encrypted = EncryptedProxyBlocking::builder(self.connection()?)
            .path(backing)?
            .build()?;
        encrypted.lock(authorization(true))?;
        Ok(())
    }

    fn block(&self, path: &str) -> Result<BlockProxyBlocking<'static>, Error> {
        Ok(BlockProxyBlocking::builder(self.connection()?)
            .path(path.to_owned())?
            .build()?)
    }

    fn image(&self, id: &VolumeId) -> Result<LoopProxyBlocking<'static>, Error> {
        Ok(LoopProxyBlocking::builder(self.connection()?)
            .path(id.as_str().to_owned())?
            .build()?)
    }

    fn connection(&self) -> Result<&Connection, Error> {
        self.connection.as_ref().ok_or(Error::Unavailable)
    }

    fn objects<T>(&self, read: impl FnOnce(&ManagedObjects) -> T) -> Result<T, Error> {
        let mut cache = self.cache.objects.lock();
        let objects = match cache.take() {
            Some(objects) => objects,
            None => ManagedObjects::read(self.connection()?, SERVICE, ROOT)?,
        };
        Ok(read(cache.insert(objects)))
    }

    fn wait_until<T>(
        &self,
        timeout: Duration,
        check: impl Fn(&ManagedObjects) -> Option<T>,
    ) -> Result<Option<T>, Error> {
        let deadline = Instant::now() + timeout;
        let mut cache = self.cache.objects.lock();
        loop {
            let objects = match cache.take() {
                Some(objects) => objects,
                None => ManagedObjects::read(self.connection()?, SERVICE, ROOT)?,
            };
            if let Some(found) = check(cache.insert(objects)) {
                return Ok(Some(found));
            }
            let left = deadline.saturating_duration_since(Instant::now());
            if left.is_zero() || self.following.is_none() {
                return Ok(None);
            }
            cache = self.cache.moved.wait_timeout(cache, left).0;
        }
    }
}

fn authorization(interactive: bool) -> HashMap<&'static str, Value<'static>> {
    if interactive {
        return HashMap::new();
    }
    HashMap::from([("auth.no_user_interaction", Value::Bool(true))])
}
