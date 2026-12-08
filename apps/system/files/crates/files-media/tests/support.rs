use std::fs::{File, OpenOptions};
use std::path::{Path, PathBuf};
use std::sync::Arc;

use std::sync::atomic::{AtomicBool, Ordering};

use files_drives::{
    Access, Attachment, Disk, DiskId, DriveKind, Error, FormatRequest, Target, VolumeId,
};
use files_media::{Disks, Job, Outcome};
use futures_util::StreamExt;
use rikka_sync::Mutex;

pub(crate) const ISO_SECTOR: usize = 2048;
const IMAGE_VOLUME: &str = "image";
const TARGET_VOLUME: &str = "target";

pub(crate) fn pattern(length: usize, seed: u8) -> Vec<u8> {
    (0..length)
        .map(|index| (index as u8).wrapping_mul(31).wrapping_add(seed))
        .collect()
}

pub(crate) fn partitioned(length: usize) -> Vec<u8> {
    let mut bytes = pattern(length, 7);
    bytes[446..510].fill(0);
    bytes[446 + 4] = 0x0c;
    bytes[446 + 12..446 + 16].copy_from_slice(&2048u32.to_le_bytes());
    bytes[510] = 0x55;
    bytes[511] = 0xAA;
    bytes
}

pub(crate) fn iso(label: &str, uefi: bool) -> Vec<u8> {
    let mut bytes = vec![0; ISO_SECTOR * 24];
    let descriptor = |bytes: &mut Vec<u8>, sector: usize, kind: u8| {
        let at = sector * ISO_SECTOR;
        bytes[at] = kind;
        bytes[at + 1..at + 6].copy_from_slice(b"CD001");
        bytes[at + 6] = 1;
        at
    };
    let primary = descriptor(&mut bytes, 16, 1);
    let mut padded = format!("{label:<32}").into_bytes();
    padded.truncate(32);
    bytes[primary + 40..primary + 72].copy_from_slice(&padded);
    let record = descriptor(&mut bytes, 17, 0);
    bytes[record + 7..record + 30].copy_from_slice(b"EL TORITO SPECIFICATION");
    bytes[record + 71..record + 75].copy_from_slice(&20u32.to_le_bytes());
    descriptor(&mut bytes, 18, 255);
    let catalog = 20 * ISO_SECTOR;
    bytes[catalog] = 0x01;
    bytes[catalog + 30] = 0x55;
    bytes[catalog + 31] = 0xAA;
    bytes[catalog + 32] = 0x88;
    bytes[catalog + 64] = 0x91;
    bytes[catalog + 65] = if uefi { 0xEF } else { 0x00 };
    bytes[catalog + 66] = 1;
    bytes[catalog + 96] = 0x88;
    bytes
}

pub(crate) fn disk(size: u64) -> Disk {
    Disk {
        id: DiskId::new("/org/freedesktop/UDisks2/block_devices/sdz"),
        device: PathBuf::from("/dev/sdz"),
        name: Some("Test Stick".to_owned()),
        label: None,
        size,
        sector: 512,
        kind: DriveKind::Removable,
        read_only: false,
        holds_system: false,
    }
}

pub(crate) fn finish(job: &Job) -> Outcome {
    rikka_worker::block_on(async {
        let mut updates = std::pin::pin!(job.updates());
        while let Some(status) = updates.next().await {
            if let Some(outcome) = status.outcome {
                return outcome;
            }
        }
        panic!("the job ended without an outcome");
    })
}

pub(crate) struct FakeDisks {
    pub(crate) device: PathBuf,
    pub(crate) image_root: PathBuf,
    pub(crate) target_root: PathBuf,
    pub(crate) label: Option<String>,
    pub(crate) image_already_attached: AtomicBool,
    pub(crate) calls: Mutex<Vec<String>>,
}

impl FakeDisks {
    pub(crate) fn new(folder: &Path, capacity: u64) -> Arc<FakeDisks> {
        let device = folder.join("device");
        File::create(&device)
            .and_then(|file| file.set_len(capacity))
            .expect("the fake device is created");
        let image_root = folder.join("image-root");
        let target_root = folder.join("target-root");
        std::fs::create_dir_all(&image_root).expect("the image root is created");
        std::fs::create_dir_all(&target_root).expect("the target root is created");
        Arc::new(FakeDisks {
            device,
            image_root,
            target_root,
            label: Some("CCCOMA_X64FRE_EN-US_DV9".to_owned()),
            image_already_attached: AtomicBool::new(false),
            calls: Mutex::new(Vec::new()),
        })
    }

    pub(crate) fn calls(&self) -> Vec<String> {
        self.calls.lock().clone()
    }

    fn record(&self, call: impl Into<String>) {
        self.calls.lock().push(call.into());
    }
}

impl Disks for FakeDisks {
    fn release(&self, _disk: &DiskId) -> Result<(), Error> {
        self.record("release");
        Ok(())
    }

    fn open_device(&self, _disk: &DiskId, access: Access) -> Result<File, Error> {
        self.record(format!("open {access:?}"));
        OpenOptions::new()
            .read(true)
            .write(access == Access::ReadWrite)
            .open(&self.device)
            .map_err(|error| Error::Open {
                path: self.device.display().to_string(),
                message: error.to_string(),
            })
    }

    fn rescan(&self, _disk: &DiskId) -> Result<(), Error> {
        self.record("rescan");
        Ok(())
    }

    fn format(&self, request: &FormatRequest) -> Result<VolumeId, Error> {
        let scheme = match &request.target {
            Target::Disk { scheme, .. } => scheme.name(),
            Target::Volume(_) => "volume",
        };
        self.record(format!(
            "format {scheme} {} {}",
            request.filesystem.name(),
            request.label
        ));
        Ok(VolumeId::new(TARGET_VOLUME))
    }

    fn mount(&self, volume: &VolumeId) -> Result<PathBuf, Error> {
        self.record(format!("mount {}", volume.as_str()));
        Ok(match volume.as_str() {
            IMAGE_VOLUME => self.image_root.clone(),
            _ => self.target_root.clone(),
        })
    }

    fn unmount(&self, volume: &VolumeId) -> Result<(), Error> {
        self.record(format!("unmount {}", volume.as_str()));
        Ok(())
    }

    fn attach_image(&self, _path: &Path) -> Result<Attachment, Error> {
        self.record("attach");
        Ok(Attachment {
            volume: VolumeId::new(IMAGE_VOLUME),
            created: !self.image_already_attached.load(Ordering::Relaxed),
        })
    }

    fn detach_image(&self, _volume: &VolumeId) -> Result<(), Error> {
        self.record("detach");
        Ok(())
    }

    fn label(&self, _volume: &VolumeId) -> Result<Option<String>, Error> {
        Ok(self.label.clone())
    }
}
