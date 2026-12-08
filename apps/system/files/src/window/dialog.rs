use std::collections::HashMap;

use files_convert::{Compression, Target};
use files_core::Location;
use files_drives::{FormatRequest, VolumeId};
use files_format::{FileSystem, LabelError, Scheme};
use rikka_ui::TextDocument;

#[derive(Clone, Debug)]
pub(crate) enum Dialog {
    Properties {
        heading: String,
        lines: Vec<(String, String)>,
    },
    ConfirmDelete {
        items: Vec<Location>,
        admin: bool,
    },
    Elevate(Elevation),
    ConfirmRun {
        program: Location,
    },
    Password {
        asking: Asking,
        typed: TextDocument,
        wrong: bool,
    },
    Compress(Compressing),
    Convert(Converting),
    CompressVideo(VideoCompression),
    Format(Formatting),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum FormatStage {
    Choosing,
    Confirming,
    Running,
    Finished,
    Failed(String),
}

impl FormatStage {
    pub(crate) fn page(&self) -> usize {
        match self {
            Self::Choosing => 0,
            Self::Confirming => 1,
            Self::Running => 2,
            Self::Finished | Self::Failed(_) => 3,
        }
    }
}

#[derive(Clone, Debug)]
pub(crate) struct Formatting {
    pub(crate) target: files_drives::Target,
    pub(crate) name: String,
    pub(crate) capacity: u64,
    pub(crate) sector: u32,
    pub(crate) offers: Vec<FileSystem>,
    pub(crate) missing: HashMap<FileSystem, String>,
    pub(crate) filesystem: FileSystem,
    pub(crate) cluster: Option<u32>,
    pub(crate) label: TextDocument,
    pub(crate) quick: bool,
    pub(crate) stage: FormatStage,
}

impl Formatting {
    pub(crate) fn clusters(&self) -> Vec<u32> {
        self.filesystem.clusters(self.capacity, self.sector)
    }

    pub(crate) fn default_cluster(&self) -> Option<u32> {
        self.filesystem.default_cluster(self.capacity, self.sector)
    }

    pub(crate) fn scheme(&self) -> Option<Scheme> {
        match &self.target {
            files_drives::Target::Disk { scheme, .. } => Some(*scheme),
            files_drives::Target::Volume(_) => None,
        }
    }

    pub(crate) fn schemes(&self) -> Vec<Scheme> {
        Scheme::ALL
            .into_iter()
            .filter(|scheme| scheme.fits(self.capacity, self.sector))
            .collect()
    }

    pub(crate) fn missing_utility(&self) -> Option<&str> {
        self.missing.get(&self.filesystem).map(String::as_str)
    }

    pub(crate) fn label_check(&self) -> Result<String, LabelError> {
        self.filesystem.normalize_label(&self.label.text())
    }

    pub(crate) fn request(&self) -> Option<FormatRequest> {
        if self.missing_utility().is_some() {
            return None;
        }
        Some(FormatRequest {
            target: self.target.clone(),
            filesystem: self.filesystem,
            label: self.label_check().ok()?,
            cluster: self.cluster.or_else(|| self.default_cluster()),
            sector: self.sector,
            erase: !self.quick,
        })
    }
}

#[derive(Clone, Debug)]
pub(crate) enum Elevation {
    Create { at: Location, folder: bool },
    Rename { at: Location, name: String },
}

#[derive(Clone, Debug)]
pub(crate) struct VideoCompression {
    pub(crate) sources: Vec<Location>,
    pub(crate) compression: Compression,
}

#[derive(Clone, Debug)]
pub(crate) struct Converting {
    pub(crate) sources: Vec<Location>,
    pub(crate) targets: Vec<Target>,
    pub(crate) target: usize,
    pub(crate) quality: usize,
    pub(crate) size: usize,
}

impl Converting {
    pub(crate) fn chosen(&self) -> Target {
        self.targets[self.target]
    }
}

#[derive(Clone, Debug)]
pub(crate) struct Compressing {
    pub(crate) sources: Vec<Location>,
    pub(crate) into: Location,
    pub(crate) name: TextDocument,
    pub(crate) format: usize,
    pub(crate) compression: usize,
    pub(crate) password: TextDocument,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Asking {
    Volume { id: VolumeId, name: String },
    Browse { archive: Location },
    Extract { archive: Location, beside: Location },
}

impl Asking {
    pub(crate) fn name(&self) -> String {
        match self {
            Self::Volume { name, .. } => name.clone(),
            Self::Browse { archive } | Self::Extract { archive, .. } => archive.name(),
        }
    }

    pub(crate) fn is_volume(&self) -> bool {
        matches!(self, Self::Volume { .. })
    }
}
