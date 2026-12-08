use std::cmp::Ordering;
use std::path::{Path, PathBuf};

use rikka_format::natural_cmp;

use crate::disk::DiskId;

#[derive(Clone, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct VolumeId(pub(crate) String);

impl VolumeId {
    #[must_use]
    pub fn new(path: impl Into<String>) -> Self {
        Self(path.into())
    }

    #[must_use]
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum DriveKind {
    Internal,
    Removable,
    Optical,
    Image,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Content {
    Filesystem(String),
    Locked,
    Unformatted,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Actions {
    pub mount: bool,
    pub unmount: bool,
    pub eject: bool,
    pub unlock: bool,
    pub lock: bool,
    pub format: bool,
    pub whole_disk: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Volume {
    pub id: VolumeId,
    pub device: PathBuf,
    pub label: Option<String>,
    pub drive: Option<String>,
    pub disk: Option<DiskId>,
    pub raw: VolumeId,
    pub size: u64,
    pub sector: u32,
    pub kind: DriveKind,
    pub content: Content,
    pub mount: Option<PathBuf>,
    pub is_root: bool,
    pub actions: Actions,
}

impl Volume {
    #[must_use]
    pub fn is_locked(&self) -> bool {
        self.content == Content::Locked
    }

    #[must_use]
    pub fn filesystem(&self) -> Option<&str> {
        match &self.content {
            Content::Filesystem(kind) => Some(kind),
            Content::Locked | Content::Unformatted => None,
        }
    }
}

const RESERVED: &[&str] = &["/boot", "/efi"];

pub(crate) fn is_reserved(at: &Path) -> bool {
    RESERVED.iter().any(|reserved| at.starts_with(reserved))
}

pub(crate) fn device_order(one: (DriveKind, &Path), other: (DriveKind, &Path)) -> Ordering {
    one.0
        .cmp(&other.0)
        .then_with(|| natural_cmp(&one.1.to_string_lossy(), &other.1.to_string_lossy()))
}

pub(crate) fn ordered(volumes: &mut Vec<Volume>) {
    volumes
        .sort_by(|one, other| device_order((one.kind, &one.device), (other.kind, &other.device)));
    volumes.dedup_by(|one, other| one.device == other.device);
}
