use std::path::PathBuf;

use crate::volume::DriveKind;

#[derive(Clone, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct DiskId(pub(crate) String);

impl DiskId {
    #[must_use]
    pub fn new(path: impl Into<String>) -> Self {
        Self(path.into())
    }

    #[must_use]
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Disk {
    pub id: DiskId,
    pub device: PathBuf,
    pub name: Option<String>,
    pub label: Option<String>,
    pub size: u64,
    pub sector: u32,
    pub kind: DriveKind,
    pub read_only: bool,
    pub holds_system: bool,
}

impl Disk {
    #[must_use]
    pub fn is_writable(&self) -> bool {
        !self.read_only && !self.holds_system && self.kind != DriveKind::Optical
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Access {
    Read,
    ReadWrite,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Survey {
    pub volumes: Vec<crate::Volume>,
    pub disks: Vec<Disk>,
    pub jobs: Vec<Job>,
}

impl Survey {
    #[must_use]
    pub fn progress(&self, block: &str) -> Option<f64> {
        self.jobs
            .iter()
            .filter(|job| job.blocks.iter().any(|each| each == block))
            .find_map(|job| job.fraction)
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Job {
    pub blocks: Vec<String>,
    pub fraction: Option<f64>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Attachment {
    pub volume: crate::VolumeId,
    pub created: bool,
}
