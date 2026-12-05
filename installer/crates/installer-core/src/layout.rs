use std::{collections::BTreeMap, fmt};

use thiserror::Error;

use crate::{
    disk::{ByteSize, Disk, Extent, Partition, PartitionType, Table},
    storage::Filesystem,
};

pub const ALIGNMENT: u64 = ByteSize::MIB;

pub const ESP_SIZE: ByteSize = ByteSize::from_mib(1024);

pub const BOOT_MINIMUM: ByteSize = ByteSize::from_mib(512);

pub const STORE_MINIMUM: ByteSize = ByteSize::from_gib(12);

pub const ROOT_MAPPER: &str = "cryptroot";

pub const BOOT_MOUNT: &str = "/boot";

pub const EFI_MOUNT: &str = "/efi";

const GPT_ENTRIES: u32 = 128;

const KEPT_MOUNTABLE: &[&str] = &["btrfs", "ext4", "f2fs", "vfat", "xfs"];

const SYSTEM_FILESYSTEMS: &[&str] = &["btrfs", "ext4", "f2fs", "xfs"];

const RESERVED_MOUNTS: &[&str] = &["/dev", "/etc", "/nix/store", "/proc", "/run", "/sys"];

#[derive(Debug, Error, Clone, PartialEq, Eq)]
pub enum LayoutError {
    #[error("Choose a disk.")]
    NoDisk,

    #[error("{disk} is in use or read-only; it may be the medium you booted from.")]
    Busy { disk: String },

    #[error("{disk} has an {table} partition table. Erase it to make a GPT first.")]
    NotGpt { disk: String, table: String },

    #[error("{disk} is {size}; this layout needs at least {needed}.")]
    TooSmall {
        disk: String,
        size: ByteSize,
        needed: ByteSize,
    },

    #[error("Only {free} is free there.")]
    NoRoom { free: ByteSize },

    #[error("A partition needs at least 1 MiB.")]
    Tiny,

    #[error("{disk} has no partition number left.")]
    Full { disk: String },

    #[error("That partition is not on the disk.")]
    Missing,

    #[error("A new partition has nothing to keep. Choose a filesystem.")]
    NothingToKeep,

    #[error("{0}")]
    BadAmount(&'static str),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Subvolume {
    pub name: String,
    pub mount: String,
}

impl Subvolume {
    #[must_use]
    pub fn new(name: impl Into<String>, mount: impl Into<String>) -> Self {
        Self {
            name: name.into(),
            mount: mount.into(),
        }
    }

    #[must_use]
    pub fn standard() -> Vec<Subvolume> {
        vec![
            Self::new("root", "/"),
            Self::new("home", "/home"),
            Self::new("nix", "/nix"),
            Self::new("snapshots", "/.snapshots"),
        ]
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Format {
    pub filesystem: Filesystem,
    pub encrypt: bool,
    pub mount: Option<String>,
    pub compress: bool,
    pub subvolumes: Vec<Subvolume>,
}

impl Format {
    #[must_use]
    pub fn new(filesystem: Filesystem) -> Self {
        Self {
            filesystem,
            encrypt: false,
            mount: None,
            compress: filesystem == Filesystem::Btrfs,
            subvolumes: Vec::new(),
        }
    }

    #[must_use]
    pub fn mounted(mut self, at: impl Into<String>) -> Self {
        self.mount = Some(at.into());
        self
    }

    #[must_use]
    pub fn boot() -> Self {
        Self::new(Filesystem::Fat32).mounted(BOOT_MOUNT)
    }

    #[must_use]
    pub fn encrypted(mut self, encrypt: bool) -> Self {
        self.encrypt = encrypt;
        self
    }

    #[must_use]
    pub fn root(filesystem: Filesystem, encrypt: bool) -> Self {
        let format = Self::new(filesystem).encrypted(encrypt);
        match filesystem {
            Filesystem::Btrfs => Self {
                subvolumes: Subvolume::standard(),
                ..format
            },
            _ => format.mounted("/"),
        }
    }

    fn uses_subvolumes(&self) -> bool {
        self.filesystem == Filesystem::Btrfs && !self.subvolumes.is_empty()
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Content {
    Keep { mount: Option<String> },
    Format(Format),
}

impl Content {
    #[must_use]
    pub fn format(&self) -> Option<&Format> {
        match self {
            Self::Format(format) => Some(format),
            Self::Keep { .. } => None,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Planned {
    pub number: u32,
    pub node: String,
    pub extent: Extent,
    pub was: Option<Partition>,
    pub content: Content,
}

impl Planned {
    fn existing(partition: &Partition) -> Self {
        Self {
            number: partition.number,
            node: partition.node.clone(),
            extent: partition.extent,
            was: Some(partition.clone()),
            content: Content::Keep { mount: None },
        }
    }

    #[must_use]
    pub fn is_new(&self) -> bool {
        self.was.is_none()
    }

    #[must_use]
    pub fn encrypted(&self) -> bool {
        self.content.format().is_some_and(|format| format.encrypt)
    }

    #[must_use]
    pub fn fstype(&self) -> Option<&str> {
        match &self.content {
            Content::Format(format) => Some(format.filesystem.fstype()),
            Content::Keep { .. } => self.was.as_ref()?.filesystem.as_deref(),
        }
    }

    #[must_use]
    pub fn mount_points(&self) -> Vec<(&str, Option<&str>)> {
        match &self.content {
            Content::Keep { mount } => mount.iter().map(|at| (at.as_str(), None)).collect(),
            Content::Format(format) if format.uses_subvolumes() => format
                .subvolumes
                .iter()
                .filter(|subvolume| !subvolume.mount.is_empty())
                .map(|subvolume| (subvolume.mount.as_str(), Some(subvolume.name.as_str())))
                .collect(),
            Content::Format(format) if format.filesystem.mounts() => {
                format.mount.iter().map(|at| (at.as_str(), None)).collect()
            }
            Content::Format(_) => Vec::new(),
        }
    }

    #[must_use]
    pub fn is_mounted_at(&self, point: &str) -> bool {
        self.mount_points().iter().any(|(at, _)| *at == point)
    }

    #[must_use]
    pub fn is_fat(&self) -> bool {
        self.fstype() == Some(Filesystem::Fat32.fstype())
    }

    #[must_use]
    pub fn short_node(&self) -> &str {
        self.node.rsplit('/').next().unwrap_or(&self.node)
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DiskPlan {
    disk: Disk,
    wiped: bool,
    partitions: Vec<Planned>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Slot<'a> {
    Partition(&'a Planned),
    Free(Extent),
}

impl DiskPlan {
    fn untouched(disk: Disk) -> Self {
        let mut partitions: Vec<Planned> = disk.partitions.iter().map(Planned::existing).collect();
        partitions.sort_by_key(|partition| partition.extent.start);
        Self {
            partitions,
            disk,
            wiped: false,
        }
    }

    #[must_use]
    pub fn disk(&self) -> &Disk {
        &self.disk
    }

    #[must_use]
    pub fn is_wiped(&self) -> bool {
        self.wiped
    }

    #[must_use]
    pub fn partitions(&self) -> &[Planned] {
        &self.partitions
    }

    #[must_use]
    pub fn partition(&self, number: u32) -> Option<&Planned> {
        self.partitions
            .iter()
            .find(|partition| partition.number == number)
    }

    #[must_use]
    pub fn takes_partitions(&self) -> bool {
        self.wiped || !matches!(self.disk.table, Table::Foreign { .. })
    }

    #[must_use]
    pub fn usable(&self) -> Extent {
        match (&self.disk.table, self.wiped) {
            (_, true) | (Table::Blank, false) => self.disk.fresh_usable(),
            (Table::Gpt { usable }, false) => *usable,
            (Table::Foreign { .. }, false) => Extent::default(),
        }
    }

    #[must_use]
    pub fn free(&self) -> Vec<Extent> {
        let usable = self.usable();
        let mut cursor = usable.start;
        let mut gaps = Vec::new();
        for partition in &self.partitions {
            gaps.push(Extent::between(cursor, partition.extent.start));
            cursor = cursor.max(partition.extent.end());
        }
        gaps.push(Extent::between(cursor, usable.end()));
        gaps.into_iter()
            .map(|gap| gap.aligned(ALIGNMENT))
            .filter(|gap| gap.size >= ALIGNMENT && usable.contains(*gap))
            .collect()
    }

    #[must_use]
    pub fn slots(&self) -> Vec<Slot<'_>> {
        let mut slots: Vec<(u64, Slot<'_>)> = self
            .partitions
            .iter()
            .map(|partition| (partition.extent.start, Slot::Partition(partition)))
            .chain(
                self.free()
                    .into_iter()
                    .map(|gap| (gap.start, Slot::Free(gap))),
            )
            .collect();
        slots.sort_by_key(|(start, _)| *start);
        slots.into_iter().map(|(_, slot)| slot).collect()
    }

    #[must_use]
    pub fn deleted(&self) -> Vec<&Partition> {
        self.disk
            .partitions
            .iter()
            .filter(|old| {
                self.wiped
                    || !self
                        .partitions
                        .iter()
                        .any(|kept| kept.was.as_ref() == Some(old))
            })
            .collect()
    }

    #[must_use]
    pub fn created(&self) -> Vec<&Planned> {
        self.partitions.iter().filter(|p| p.is_new()).collect()
    }

    #[must_use]
    pub fn is_changed(&self) -> bool {
        self.wiped
            || !self.deleted().is_empty()
            || self
                .partitions
                .iter()
                .any(|partition| partition.content != Content::Keep { mount: None })
    }

    fn next_number(&self) -> Option<u32> {
        (1..=GPT_ENTRIES).find(|number| self.partition(*number).is_none())
    }

    fn insert(&mut self, planned: Planned) {
        let at = self
            .partitions
            .iter()
            .position(|partition| partition.extent.start > planned.extent.start)
            .unwrap_or(self.partitions.len());
        self.partitions.insert(at, planned);
    }

    fn new_partition(&self, number: u32, extent: Extent, format: Format) -> Planned {
        Planned {
            number,
            node: self.disk.partition_node(number),
            extent,
            was: None,
            content: Content::Format(format),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Mount {
    pub point: String,
    pub device: String,
    pub fstype: String,
    pub options: Vec<String>,
    pub subvolume: Option<String>,
    pub formatted: bool,
}

impl Mount {
    #[must_use]
    pub fn mount_options(&self) -> Vec<String> {
        let mut options = self.options.clone();
        if let Some(subvolume) = &self.subvolume {
            options.push(format!("subvol={subvolume}"));
        }
        options
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Flaw {
    NoRoot,
    NoEsp,
    EfiWithoutBoot,
    BootNotFat(String),
    BootEncrypted(String),
    BootTooSmall { size: ByteSize, split: bool },
    NotSystemFilesystem { point: String, fstype: String },
    StoreTooSmall(ByteSize),
    DuplicateMount(String),
    BadMount(String),
    BadSubvolume(String),
    MountAndSubvolumes(String),
    CannotMount { node: String, fstype: String },
    FatEncrypted(String),
}

impl fmt::Display for Flaw {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::NoRoot => f.write_str("Choose a partition for /."),
            Self::NoEsp => write!(
                f,
                "Mount an EFI system partition (FAT32) at {BOOT_MOUNT} or {EFI_MOUNT}."
            ),
            Self::EfiWithoutBoot => write!(
                f,
                "With the EFI system partition at {EFI_MOUNT}, add a FAT32 partition at \
                 {BOOT_MOUNT}."
            ),
            Self::BootNotFat(point) => write!(f, "{point} must be FAT32."),
            Self::BootEncrypted(point) => write!(f, "{point} cannot be encrypted."),
            Self::BootTooSmall { size, split: true } => write!(
                f,
                "{BOOT_MOUNT} is {size}; kernels need at least {BOOT_MINIMUM}."
            ),
            Self::BootTooSmall { size, split: false } => write!(
                f,
                "{BOOT_MOUNT} is {size}; kernels need at least {BOOT_MINIMUM}. Mount this \
                 EFI system partition at {EFI_MOUNT} and add a {BOOT_MOUNT} partition."
            ),
            Self::NotSystemFilesystem { point, fstype } => {
                write!(f, "{point} cannot be {fstype}; use btrfs or ext4.")
            }
            Self::StoreTooSmall(size) => write!(
                f,
                "The partition holding /nix is {size}; it needs at least {STORE_MINIMUM}."
            ),
            Self::DuplicateMount(point) => write!(f, "{point} is mounted twice."),
            Self::BadMount(point) => write!(
                f,
                "\"{point}\" is not a mount point. Use an absolute path such as /data."
            ),
            Self::BadSubvolume(name) => write!(
                f,
                "\"{name}\" is not a subvolume name. Use letters, digits, '-', '_' and '.'."
            ),
            Self::MountAndSubvolumes(node) => write!(
                f,
                "{node} has subvolumes and its own mount point; keep one of them."
            ),
            Self::CannotMount { node, fstype } => {
                write!(f, "{node} holds {fstype}, which cannot be mounted here.")
            }
            Self::FatEncrypted(node) => write!(f, "{node} is FAT32 and cannot be encrypted."),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Change {
    NewTable {
        disk: String,
        erases: bool,
    },
    Delete {
        node: String,
        size: ByteSize,
        what: String,
    },
    Create {
        node: String,
        size: ByteSize,
        kind: &'static str,
    },
    Retype {
        node: String,
        kind: &'static str,
    },
    Format {
        node: String,
        filesystem: Filesystem,
        encrypt: bool,
        erases: bool,
    },
    Mount {
        node: String,
        point: String,
        subvolume: Option<String>,
    },
}

impl Change {
    #[must_use]
    pub fn destroys(&self) -> bool {
        match self {
            Self::NewTable { erases, .. } | Self::Format { erases, .. } => *erases,
            Self::Delete { .. } => true,
            Self::Create { .. } | Self::Retype { .. } | Self::Mount { .. } => false,
        }
    }
}

impl fmt::Display for Change {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::NewTable { disk, erases: true } => {
                write!(f, "Erase {disk} and write a new GPT")
            }
            Self::NewTable {
                disk,
                erases: false,
            } => write!(f, "Write a new GPT on {disk}"),
            Self::Delete { node, size, what } => write!(f, "Delete {node} ({what}, {size})"),
            Self::Create { node, size, kind } => write!(f, "Create {node}: {size} {kind}"),
            Self::Retype { node, kind } => write!(f, "Mark {node} as {kind}"),
            Self::Format {
                node,
                filesystem,
                encrypt,
                ..
            } => {
                let lock = if *encrypt { " in LUKS2" } else { "" };
                write!(f, "Format {node} as {}{lock}", filesystem.label())
            }
            Self::Mount {
                node,
                point,
                subvolume: Some(subvolume),
            } => write!(f, "Mount {node} subvolume {subvolume} at {point}"),
            Self::Mount {
                node,
                point,
                subvolume: None,
            } => write!(f, "Mount {node} at {point}"),
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Layout {
    disks: Vec<DiskPlan>,
}

type Edit<T = ()> = Result<T, LayoutError>;

impl Layout {
    #[must_use]
    pub fn new(disks: Vec<Disk>) -> Self {
        Self {
            disks: disks.into_iter().map(DiskPlan::untouched).collect(),
        }
    }

    pub fn erase(disk: &Disk, filesystem: Filesystem, encrypt: bool) -> Edit<Self> {
        let mut layout = Self::new(vec![disk.clone()]);
        layout.suggest(0, filesystem, encrypt)?;
        Ok(layout)
    }

    #[must_use]
    pub fn disks(&self) -> &[DiskPlan] {
        &self.disks
    }

    fn editable(&mut self, disk: usize) -> Edit<&mut DiskPlan> {
        let plan = self.disks.get_mut(disk).ok_or(LayoutError::Missing)?;
        if !plan.disk.is_editable() {
            return Err(LayoutError::Busy {
                disk: plan.disk.name.clone(),
            });
        }
        Ok(plan)
    }

    fn restructurable(&self, disk: usize) -> Edit {
        let plan = self.disks.get(disk).ok_or(LayoutError::Missing)?;
        if !plan.disk.is_editable() {
            return Err(LayoutError::Busy {
                disk: plan.disk.name.clone(),
            });
        }
        if !plan.takes_partitions() {
            return Err(LayoutError::NotGpt {
                disk: plan.disk.name.clone(),
                table: plan.disk.table.label().to_owned(),
            });
        }
        Ok(())
    }

    pub fn wipe(&mut self, disk: usize) -> Edit {
        let plan = self.editable(disk)?;
        plan.wiped = true;
        plan.partitions.clear();
        Ok(())
    }

    pub fn revert(&mut self, disk: usize) -> Edit {
        let plan = self.editable(disk)?;
        *plan = DiskPlan::untouched(plan.disk.clone());
        Ok(())
    }

    pub fn suggest(&mut self, disk: usize, filesystem: Filesystem, encrypt: bool) -> Edit {
        let plan = self.editable(disk)?;
        let usable = plan.disk.fresh_usable().aligned(ALIGNMENT);
        let needed = ByteSize(ESP_SIZE.bytes() + STORE_MINIMUM.bytes());
        if usable.size < needed.bytes() {
            return Err(LayoutError::TooSmall {
                disk: plan.disk.name.clone(),
                size: plan.disk.size,
                needed,
            });
        }
        plan.wiped = true;
        plan.partitions.clear();
        let esp = Extent::new(usable.start, ESP_SIZE.bytes());
        let root = Extent::between(esp.end(), usable.end());
        let first = plan.new_partition(1, esp, Format::boot());
        let second = plan.new_partition(2, root, Format::root(filesystem, encrypt));
        plan.partitions = vec![first, second];
        Ok(())
    }

    pub fn install_into(
        &mut self,
        disk: usize,
        free: Extent,
        filesystem: Filesystem,
        encrypt: bool,
    ) -> Edit {
        self.restructurable(disk)?;
        let mut next = self.clone();
        let region = next.region(disk, free)?;

        let boot = match (next.mounted_at(BOOT_MOUNT).is_some(), next.reusable_esp()) {
            (true, _) => None,
            (false, Some((esp_disk, number, size))) => {
                let at = if size >= BOOT_MINIMUM.bytes() {
                    BOOT_MOUNT
                } else {
                    EFI_MOUNT
                };
                next.change(
                    esp_disk,
                    number,
                    Content::Keep {
                        mount: Some(at.to_owned()),
                    },
                )?;
                (at == EFI_MOUNT).then(Format::boot)
            }
            (false, None) => Some(Format::boot()),
        };

        let boot_size = boot.as_ref().map_or(0, |_| ESP_SIZE.bytes());
        if region.size < boot_size + STORE_MINIMUM.bytes() {
            return Err(LayoutError::NoRoom {
                free: region.length(),
            });
        }

        let mut cursor = region;
        if let Some(format) = boot {
            next.create(disk, cursor, ESP_SIZE, format)?;
            cursor = Extent::between(cursor.start + ESP_SIZE.bytes(), cursor.end());
        }
        next.create(
            disk,
            cursor,
            cursor.length(),
            Format::root(filesystem, encrypt),
        )?;
        *self = next;
        Ok(())
    }

    fn reusable_esp(&self) -> Option<(usize, u32, u64)> {
        self.disks
            .iter()
            .enumerate()
            .filter(|(_, plan)| plan.disk.is_editable())
            .flat_map(|(index, plan)| {
                plan.partitions
                    .iter()
                    .map(move |partition| (index, partition))
            })
            .find(|(_, partition)| {
                partition
                    .was
                    .as_ref()
                    .is_some_and(|was| was.kind == PartitionType::Esp)
                    && partition.content == Content::Keep { mount: None }
            })
            .map(|(index, partition)| (index, partition.number, partition.extent.size))
    }

    fn region(&self, disk: usize, at: Extent) -> Edit<Extent> {
        let plan = self.disks.get(disk).ok_or(LayoutError::Missing)?;
        plan.free()
            .into_iter()
            .find(|gap| gap.contains(Extent::new(at.start, 0)) && at.start < gap.end())
            .map(|gap| Extent::between(at.start.max(gap.start), gap.end()))
            .ok_or(LayoutError::NoRoom { free: ByteSize(0) })
    }

    pub fn create(&mut self, disk: usize, at: Extent, size: ByteSize, format: Format) -> Edit<u32> {
        self.restructurable(disk)?;
        let region = self.region(disk, at)?;
        let size = size.bytes() / ALIGNMENT * ALIGNMENT;
        if size == 0 {
            return Err(LayoutError::Tiny);
        }
        if size > region.size {
            return Err(LayoutError::NoRoom {
                free: region.length(),
            });
        }
        let plan = &mut self.disks[disk];
        let number = plan.next_number().ok_or(LayoutError::Full {
            disk: plan.disk.name.clone(),
        })?;
        if plan.disk.table == Table::Blank {
            plan.wiped = true;
        }
        let planned = plan.new_partition(number, Extent::new(region.start, size), format);
        plan.insert(planned);
        Ok(number)
    }

    pub fn change(&mut self, disk: usize, number: u32, content: Content) -> Edit {
        let plan = self.editable(disk)?;
        let partition = plan
            .partitions
            .iter_mut()
            .find(|partition| partition.number == number)
            .ok_or(LayoutError::Missing)?;
        if partition.is_new() && matches!(content, Content::Keep { .. }) {
            return Err(LayoutError::NothingToKeep);
        }
        partition.content = content;
        Ok(())
    }

    pub fn delete(&mut self, disk: usize, number: u32) -> Edit {
        self.restructurable(disk)?;
        let plan = &mut self.disks[disk];
        let before = plan.partitions.len();
        plan.partitions
            .retain(|partition| partition.number != number);
        if plan.partitions.len() == before {
            return Err(LayoutError::Missing);
        }
        Ok(())
    }

    fn planned(&self) -> impl Iterator<Item = (&DiskPlan, &Planned)> {
        self.disks.iter().flat_map(|plan| {
            plan.partitions
                .iter()
                .map(move |partition| (plan, partition))
        })
    }

    fn mounted_at(&self, point: &str) -> Option<&Planned> {
        self.planned()
            .map(|(_, partition)| partition)
            .find(|partition| partition.is_mounted_at(point))
    }

    #[must_use]
    pub fn splits_boot(&self) -> bool {
        self.mounted_at(EFI_MOUNT).is_some()
    }

    #[must_use]
    pub fn encrypts(&self) -> bool {
        self.planned().any(|(_, partition)| partition.encrypted())
    }

    #[must_use]
    pub fn kind(&self, partition: &Planned) -> PartitionType {
        let boot = |fat: bool| {
            if !fat {
                None
            } else if partition.is_mounted_at(EFI_MOUNT) {
                Some(PartitionType::Esp)
            } else if partition.is_mounted_at(BOOT_MOUNT) {
                Some(match self.splits_boot() {
                    true => PartitionType::Xbootldr,
                    false => PartitionType::Esp,
                })
            } else {
                None
            }
        };
        match &partition.content {
            Content::Keep { .. } => boot(partition.is_fat()).unwrap_or_else(|| {
                partition
                    .was
                    .as_ref()
                    .map_or(PartitionType::LinuxFilesystem, |was| was.kind.clone())
            }),
            Content::Format(format) => match format.filesystem {
                Filesystem::Fat32 => boot(true).unwrap_or(PartitionType::MicrosoftData),
                Filesystem::Swap => PartitionType::Swap,
                _ if format.encrypt => PartitionType::Luks,
                _ if partition.is_mounted_at("/") => PartitionType::LinuxRoot,
                _ if partition.is_mounted_at("/home") => PartitionType::LinuxHome,
                _ => PartitionType::LinuxFilesystem,
            },
        }
    }

    #[must_use]
    pub fn retyped<'a>(&self, plan: &'a DiskPlan) -> Vec<(&'a Planned, PartitionType)> {
        if !matches!(plan.disk.table, Table::Gpt { .. }) || plan.wiped {
            return Vec::new();
        }
        plan.partitions
            .iter()
            .filter_map(|partition| {
                let was = partition.was.as_ref()?;
                let kind = self.kind(partition);
                (kind != was.kind && kind.gpt_code().is_some()).then_some((partition, kind))
            })
            .collect()
    }

    #[must_use]
    pub fn rewrites_table(&self, plan: &DiskPlan) -> bool {
        plan.wiped
            || !plan.deleted().is_empty()
            || !plan.created().is_empty()
            || !self.retyped(plan).is_empty()
    }

    #[must_use]
    pub fn gpt_name(&self, partition: &Planned) -> &'static str {
        if partition.is_mounted_at("/") {
            return "RIKKA-ROOT";
        }
        match self.kind(partition) {
            PartitionType::Esp => "RIKKA-ESP",
            PartitionType::Xbootldr => "RIKKA-BOOT",
            PartitionType::Swap => "RIKKA-SWAP",
            PartitionType::LinuxHome => "RIKKA-HOME",
            _ if partition.is_mounted_at("/home") => "RIKKA-HOME",
            _ => "RIKKA-DATA",
        }
    }

    #[must_use]
    pub fn filesystem_label(&self, partition: &Planned) -> String {
        let format = partition.content.format();
        match format.map(|format| format.filesystem) {
            Some(Filesystem::Swap) => "swap".to_owned(),
            Some(Filesystem::Fat32) => match self.kind(partition) {
                PartitionType::Xbootldr => "BOOT".to_owned(),
                PartitionType::Esp => "ESP".to_owned(),
                _ => "DATA".to_owned(),
            },
            _ if partition.is_mounted_at("/") => "nixos".to_owned(),
            _ => partition
                .mount_points()
                .first()
                .and_then(|(at, _)| at.rsplit('/').next())
                .filter(|name| !name.is_empty())
                .map_or_else(|| "data".to_owned(), |name| name.chars().take(16).collect()),
        }
    }

    #[must_use]
    pub fn mapper(&self, partition: &Planned) -> Option<String> {
        if !partition.encrypted() {
            return None;
        }
        Some(match partition.is_mounted_at("/") {
            true => ROOT_MAPPER.to_owned(),
            false => format!("crypt-{}", partition.short_node()),
        })
    }

    #[must_use]
    pub fn device(&self, partition: &Planned) -> String {
        self.mapper(partition).map_or_else(
            || partition.node.clone(),
            |name| format!("/dev/mapper/{name}"),
        )
    }

    #[must_use]
    pub fn formatted(&self) -> Vec<(&Planned, &Format)> {
        self.planned()
            .filter_map(|(_, partition)| Some((partition, partition.content.format()?)))
            .collect()
    }

    #[must_use]
    pub fn mounts(&self) -> Vec<Mount> {
        let mut mounts: Vec<Mount> = self
            .planned()
            .flat_map(|(_, partition)| {
                partition
                    .mount_points()
                    .into_iter()
                    .filter_map(move |(point, subvolume)| {
                        let fstype = partition.fstype()?.to_owned();
                        Some(Mount {
                            point: point.to_owned(),
                            device: self.device(partition),
                            options: self.options(partition, point, &fstype),
                            fstype,
                            subvolume: subvolume.map(str::to_owned),
                            formatted: partition.content.format().is_some(),
                        })
                    })
            })
            .collect();
        mounts.sort_by(|a, b| {
            depth(&a.point)
                .cmp(&depth(&b.point))
                .then(a.point.cmp(&b.point))
        });
        mounts
    }

    fn options(&self, partition: &Planned, point: &str, fstype: &str) -> Vec<String> {
        if fstype == Filesystem::Fat32.fstype() && (point == BOOT_MOUNT || point == EFI_MOUNT) {
            return vec!["fmask=0077".to_owned(), "dmask=0077".to_owned()];
        }
        let Some(format) = partition.content.format() else {
            return Vec::new();
        };
        let mut options = Vec::new();
        if format.filesystem == Filesystem::Btrfs && format.compress {
            options.push("compress=zstd:1".to_owned());
        }
        if matches!(format.filesystem, Filesystem::Btrfs | Filesystem::Ext4) {
            options.push("noatime".to_owned());
        }
        options
    }

    #[must_use]
    pub fn problems(&self) -> Vec<Flaw> {
        let mut flaws = Vec::new();
        let mut seen: BTreeMap<&str, usize> = BTreeMap::new();

        for (_, partition) in self.planned() {
            self.partition_flaws(partition, &mut flaws);
            for (point, _) in partition.mount_points() {
                *seen.entry(point).or_default() += 1;
            }
        }
        for (point, count) in &seen {
            if !is_mount_point(point) {
                flaws.push(Flaw::BadMount((*point).to_owned()));
            } else if *count > 1 {
                flaws.push(Flaw::DuplicateMount((*point).to_owned()));
            }
        }

        if self.mounted_at("/").is_none() {
            flaws.push(Flaw::NoRoot);
        }
        self.boot_flaws(&mut flaws);
        self.system_flaws(&mut flaws);
        self.store_flaws(&mut flaws);
        flaws
    }

    fn partition_flaws(&self, partition: &Planned, flaws: &mut Vec<Flaw>) {
        match &partition.content {
            Content::Keep { mount: Some(_) } => {
                let fstype = partition.fstype().unwrap_or("nothing");
                if !is_mountable(fstype) {
                    flaws.push(Flaw::CannotMount {
                        node: partition.node.clone(),
                        fstype: fstype.to_owned(),
                    });
                }
            }
            Content::Keep { mount: None } => {}
            Content::Format(format) => {
                if format.encrypt && !format.filesystem.encrypts() {
                    flaws.push(Flaw::FatEncrypted(partition.node.clone()));
                }
                if format.filesystem == Filesystem::Btrfs {
                    if !format.subvolumes.is_empty() && format.mount.is_some() {
                        flaws.push(Flaw::MountAndSubvolumes(partition.node.clone()));
                    }
                    for subvolume in &format.subvolumes {
                        if !is_subvolume_name(&subvolume.name) {
                            flaws.push(Flaw::BadSubvolume(subvolume.name.clone()));
                        }
                    }
                }
            }
        }
    }

    fn boot_flaws(&self, flaws: &mut Vec<Flaw>) {
        for point in [BOOT_MOUNT, EFI_MOUNT] {
            if let Some(partition) = self.mounted_at(point) {
                if !partition.is_fat() {
                    flaws.push(Flaw::BootNotFat(point.to_owned()));
                }
                if partition.encrypted() {
                    flaws.push(Flaw::BootEncrypted(point.to_owned()));
                }
            }
        }
        match (self.mounted_at(EFI_MOUNT), self.mounted_at(BOOT_MOUNT)) {
            (None, None) => flaws.push(Flaw::NoEsp),
            (Some(_), None) => flaws.push(Flaw::EfiWithoutBoot),
            (efi, Some(boot)) if boot.extent.size < BOOT_MINIMUM.bytes() => {
                flaws.push(Flaw::BootTooSmall {
                    size: boot.extent.length(),
                    split: efi.is_some(),
                });
            }
            _ => {}
        }
    }

    fn system_flaws(&self, flaws: &mut Vec<Flaw>) {
        for point in ["/", "/nix"] {
            if let Some(fstype) = self.mounted_at(point).and_then(Planned::fstype)
                && !SYSTEM_FILESYSTEMS.contains(&fstype)
            {
                flaws.push(Flaw::NotSystemFilesystem {
                    point: point.to_owned(),
                    fstype: fstype.to_owned(),
                });
            }
        }
    }

    fn store_flaws(&self, flaws: &mut Vec<Flaw>) {
        let store = self.mounted_at("/nix").or_else(|| self.mounted_at("/"));
        if let Some(store) = store
            && store.extent.size < STORE_MINIMUM.bytes()
        {
            flaws.push(Flaw::StoreTooSmall(store.extent.length()));
        }
    }

    #[must_use]
    pub fn changes(&self) -> Vec<Change> {
        let mut changes = Vec::new();
        for plan in &self.disks {
            if plan.wiped {
                changes.push(Change::NewTable {
                    disk: plan.disk.path.clone(),
                    erases: plan.disk.table != Table::Blank,
                });
            } else {
                for old in plan.deleted() {
                    changes.push(Change::Delete {
                        node: old.node.clone(),
                        size: old.extent.length(),
                        what: old.describe(),
                    });
                }
            }
            for partition in plan.created() {
                changes.push(Change::Create {
                    node: partition.node.clone(),
                    size: partition.extent.length(),
                    kind: self.kind(partition).label(),
                });
            }
            for (partition, kind) in self.retyped(plan) {
                changes.push(Change::Retype {
                    node: partition.node.clone(),
                    kind: kind.label(),
                });
            }
        }
        for (partition, format) in self.formatted() {
            changes.push(Change::Format {
                node: partition.node.clone(),
                filesystem: format.filesystem,
                encrypt: format.encrypt,
                erases: !partition.is_new(),
            });
        }
        for (_, partition) in self.planned() {
            for (point, subvolume) in partition.mount_points() {
                changes.push(Change::Mount {
                    node: partition.node.clone(),
                    point: point.to_owned(),
                    subvolume: subvolume.map(str::to_owned),
                });
            }
        }
        changes
    }
}

fn depth(point: &str) -> usize {
    point.split('/').filter(|part| !part.is_empty()).count()
}

#[must_use]
pub fn is_mountable(fstype: &str) -> bool {
    KEPT_MOUNTABLE.contains(&fstype)
}

#[must_use]
pub fn is_mount_point(point: &str) -> bool {
    if point == "/" {
        return true;
    }
    let Some(rest) = point.strip_prefix('/') else {
        return false;
    };
    !RESERVED_MOUNTS.contains(&point)
        && rest.split('/').all(|part| {
            !part.is_empty()
                && part != "."
                && part != ".."
                && part
                    .chars()
                    .all(|ch| ch.is_ascii_alphanumeric() || "._-".contains(ch))
        })
}

#[must_use]
pub fn is_subvolume_name(name: &str) -> bool {
    !name.is_empty()
        && name != "."
        && name != ".."
        && name
            .chars()
            .all(|ch| ch.is_ascii_alphanumeric() || "._-@".contains(ch))
}
