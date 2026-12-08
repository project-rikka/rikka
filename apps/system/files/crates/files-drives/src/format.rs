use std::collections::HashMap;

use files_format::{FileSystem, Scheme};
use zbus::zvariant::Value;

use crate::disk::DiskId;
use crate::volume::VolumeId;

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Target {
    Volume(VolumeId),
    Disk { id: DiskId, scheme: Scheme },
}

impl Target {
    #[must_use]
    pub fn block(&self) -> &str {
        match self {
            Target::Volume(id) => id.as_str(),
            Target::Disk { id, .. } => id.as_str(),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FormatRequest {
    pub target: Target,
    pub filesystem: FileSystem,
    pub label: String,
    pub cluster: Option<u32>,
    pub sector: u32,
    pub erase: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Availability {
    Ready,
    Missing { utility: String },
}

const ERASE_ZEROES: &str = "zero";

impl FormatRequest {
    pub(crate) fn filesystem_options(&self, erase: bool) -> HashMap<&'static str, Value<'static>> {
        let mut options = HashMap::from([("tear-down", Value::Bool(true))]);
        if !self.label.is_empty() {
            options.insert("label", Value::from(self.label.clone()));
        }
        if self.filesystem.is_unix() {
            options.insert("take-ownership", Value::Bool(true));
        }
        let args = self.filesystem.mkfs_args(self.cluster, self.sector);
        if !args.is_empty() {
            options.insert("mkfs-args", Value::from(args));
        }
        if erase {
            options.insert("erase", Value::from(ERASE_ZEROES));
        }
        if matches!(self.target, Target::Volume(_)) {
            options.insert("update-partition-type", Value::Bool(true));
        }
        options
    }

    pub(crate) fn table_options(&self) -> HashMap<&'static str, Value<'static>> {
        let mut options = HashMap::from([("tear-down", Value::Bool(true))]);
        if self.erase {
            options.insert("erase", Value::from(ERASE_ZEROES));
        }
        options
    }
}
