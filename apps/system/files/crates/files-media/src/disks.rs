use std::fs::File;
use std::path::{Path, PathBuf};

use files_drives::{Access, Attachment, DiskId, Drives, Error, FormatRequest, VolumeId};

pub trait Disks: Send + Sync {
    fn release(&self, disk: &DiskId) -> Result<(), Error>;
    fn open_device(&self, disk: &DiskId, access: Access) -> Result<File, Error>;
    fn rescan(&self, disk: &DiskId) -> Result<(), Error>;
    fn format(&self, request: &FormatRequest) -> Result<VolumeId, Error>;
    fn mount(&self, volume: &VolumeId) -> Result<PathBuf, Error>;
    fn unmount(&self, volume: &VolumeId) -> Result<(), Error>;
    fn attach_image(&self, path: &Path) -> Result<Attachment, Error>;
    fn detach_image(&self, volume: &VolumeId) -> Result<(), Error>;
    fn label(&self, volume: &VolumeId) -> Result<Option<String>, Error>;
}

impl Disks for Drives {
    fn release(&self, disk: &DiskId) -> Result<(), Error> {
        Drives::release(self, disk)
    }

    fn open_device(&self, disk: &DiskId, access: Access) -> Result<File, Error> {
        Drives::open_device(self, disk, access)
    }

    fn rescan(&self, disk: &DiskId) -> Result<(), Error> {
        Drives::rescan(self, disk)
    }

    fn format(&self, request: &FormatRequest) -> Result<VolumeId, Error> {
        Drives::format(self, request)
    }

    fn mount(&self, volume: &VolumeId) -> Result<PathBuf, Error> {
        Drives::mount(self, volume, true)
    }

    fn unmount(&self, volume: &VolumeId) -> Result<(), Error> {
        Drives::unmount(self, volume)
    }

    fn attach_image(&self, path: &Path) -> Result<Attachment, Error> {
        Drives::attach_image(self, path)
    }

    fn detach_image(&self, volume: &VolumeId) -> Result<(), Error> {
        Drives::detach_image(self, volume)
    }

    fn label(&self, volume: &VolumeId) -> Result<Option<String>, Error> {
        Drives::label(self, volume)
    }
}
