use crate::clusters;
use crate::label::{FAT_FORBIDDEN, LabelError, Measure, Rule, WINDOWS_FORBIDDEN};
use crate::scheme::Scheme;
use crate::units::{GIB, MIB};

const BASIC_DATA: &str = "ebd0a0a2-b9e5-4433-87c0-68b6b72699c7";
const LINUX_DATA: &str = "0fc63daf-8483-4772-8e79-3d69d8477de4";
const MBR_FAT32_LBA: &str = "0x0c";
const MBR_NTFS_EXFAT: &str = "0x07";
const MBR_LINUX: &str = "0x83";
const FAT32_LARGEST_SUGGESTED: u64 = 32 * GIB;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum FileSystem {
    Fat32,
    ExFat,
    Ntfs,
    Ext4,
    Btrfs,
    Xfs,
    F2fs,
}

impl FileSystem {
    pub const ALL: [FileSystem; 7] = [
        FileSystem::Fat32,
        FileSystem::ExFat,
        FileSystem::Ntfs,
        FileSystem::Ext4,
        FileSystem::Btrfs,
        FileSystem::Xfs,
        FileSystem::F2fs,
    ];

    #[must_use]
    pub const fn name(self) -> &'static str {
        match self {
            FileSystem::Fat32 => "FAT32",
            FileSystem::ExFat => "exFAT",
            FileSystem::Ntfs => "NTFS",
            FileSystem::Ext4 => "ext4",
            FileSystem::Btrfs => "Btrfs",
            FileSystem::Xfs => "XFS",
            FileSystem::F2fs => "F2FS",
        }
    }

    #[must_use]
    pub const fn udisks_type(self) -> &'static str {
        match self {
            FileSystem::Fat32 => "vfat",
            FileSystem::ExFat => "exfat",
            FileSystem::Ntfs => "ntfs",
            FileSystem::Ext4 => "ext4",
            FileSystem::Btrfs => "btrfs",
            FileSystem::Xfs => "xfs",
            FileSystem::F2fs => "f2fs",
        }
    }

    #[must_use]
    pub fn from_udisks(id_type: &str) -> Option<FileSystem> {
        Self::ALL
            .into_iter()
            .find(|filesystem| filesystem.udisks_type() == id_type)
    }

    #[must_use]
    pub const fn is_unix(self) -> bool {
        matches!(
            self,
            FileSystem::Ext4 | FileSystem::Btrfs | FileSystem::Xfs | FileSystem::F2fs
        )
    }

    #[must_use]
    pub fn suggested(size: u64, sector: u32, current: Option<FileSystem>) -> FileSystem {
        if let Some(current) = current.filter(|current| current.fits(size, sector)) {
            return current;
        }
        if size <= FAT32_LARGEST_SUGGESTED && FileSystem::Fat32.fits(size, sector) {
            FileSystem::Fat32
        } else {
            FileSystem::ExFat
        }
    }

    #[must_use]
    pub fn fits(self, size: u64, sector: u32) -> bool {
        match self {
            FileSystem::Fat32 => !clusters::fat32(size, sector).is_empty(),
            FileSystem::ExFat => !clusters::exfat(size, sector).is_empty(),
            FileSystem::Ntfs => !clusters::ntfs(size, sector).is_empty(),
            FileSystem::Ext4 => size >= 2 * MIB,
            FileSystem::Btrfs => size >= 128 * MIB,
            FileSystem::Xfs => size >= 300 * MIB,
            FileSystem::F2fs => size >= 64 * MIB,
        }
    }

    #[must_use]
    pub fn clusters(self, size: u64, sector: u32) -> Vec<u32> {
        match self {
            FileSystem::Fat32 => clusters::fat32(size, sector),
            FileSystem::ExFat => clusters::exfat(size, sector),
            FileSystem::Ntfs => clusters::ntfs(size, sector),
            FileSystem::Ext4 | FileSystem::Xfs => clusters::blocks(sector),
            FileSystem::Btrfs | FileSystem::F2fs => Vec::new(),
        }
    }

    #[must_use]
    pub fn default_cluster(self, size: u64, sector: u32) -> Option<u32> {
        let wanted = match self {
            FileSystem::Fat32 => clusters::fat32_default(size),
            FileSystem::ExFat => clusters::exfat_default(size),
            FileSystem::Ntfs => clusters::ntfs_default(size),
            FileSystem::Ext4 | FileSystem::Btrfs | FileSystem::Xfs | FileSystem::F2fs => {
                return None;
            }
        };
        clusters::nearest(wanted.max(sector), &self.clusters(size, sector))
    }

    #[must_use]
    pub fn mkfs_args(self, cluster: Option<u32>, sector: u32) -> Vec<String> {
        let mut args = Vec::new();
        if self == FileSystem::Fat32 {
            args.extend(["-F".to_owned(), "32".to_owned()]);
        }
        let Some(cluster) = cluster else {
            return args;
        };
        match self {
            FileSystem::Fat32 => {
                args.extend(["-s".to_owned(), (cluster / sector.max(1)).to_string()]);
            }
            FileSystem::ExFat | FileSystem::Ntfs => {
                args.extend(["-c".to_owned(), cluster.to_string()]);
            }
            FileSystem::Ext4 => args.extend(["-b".to_owned(), cluster.to_string()]),
            FileSystem::Xfs => args.extend(["-b".to_owned(), format!("size={cluster}")]),
            FileSystem::Btrfs | FileSystem::F2fs => {}
        }
        args
    }

    #[must_use]
    pub const fn partition_type(self, scheme: Scheme) -> &'static str {
        match (scheme, self) {
            (Scheme::Gpt, FileSystem::Fat32 | FileSystem::ExFat | FileSystem::Ntfs) => BASIC_DATA,
            (Scheme::Gpt, _) => LINUX_DATA,
            (Scheme::Mbr, FileSystem::Fat32) => MBR_FAT32_LBA,
            (Scheme::Mbr, FileSystem::ExFat | FileSystem::Ntfs) => MBR_NTFS_EXFAT,
            (Scheme::Mbr, _) => MBR_LINUX,
        }
    }

    pub fn normalize_label(self, label: &str) -> Result<String, LabelError> {
        self.label_rule().normalize(label)
    }

    #[must_use]
    pub fn fit_label(self, label: &str) -> String {
        self.label_rule().fit(label)
    }

    #[must_use]
    pub const fn label_limit(self) -> usize {
        self.label_rule().limit
    }

    const fn label_rule(self) -> Rule {
        match self {
            FileSystem::Fat32 => Rule {
                limit: 11,
                measure: Measure::Bytes,
                forbidden: FAT_FORBIDDEN,
                ascii_upper: true,
            },
            FileSystem::ExFat => Rule {
                limit: 11,
                measure: Measure::Utf16,
                forbidden: WINDOWS_FORBIDDEN,
                ascii_upper: false,
            },
            FileSystem::Ntfs => Rule {
                limit: 32,
                measure: Measure::Utf16,
                forbidden: "",
                ascii_upper: false,
            },
            FileSystem::Ext4 => Rule {
                limit: 16,
                measure: Measure::Bytes,
                forbidden: "",
                ascii_upper: false,
            },
            FileSystem::Btrfs => Rule {
                limit: 255,
                measure: Measure::Bytes,
                forbidden: "",
                ascii_upper: false,
            },
            FileSystem::Xfs => Rule {
                limit: 12,
                measure: Measure::Bytes,
                forbidden: "",
                ascii_upper: false,
            },
            FileSystem::F2fs => Rule {
                limit: 512,
                measure: Measure::Utf16,
                forbidden: "",
                ascii_upper: false,
            },
        }
    }
}
