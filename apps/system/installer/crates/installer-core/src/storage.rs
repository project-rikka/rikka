use std::str::FromStr;

use crate::{
    disk::{ByteSize, Disk, Extent},
    layout::{ALIGNMENT, AmountIssue, DiskPlan, Layout, LayoutError},
    secret::Secret,
};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Filesystem {
    #[default]
    Btrfs,
    Ext4,
    Fat32,
    Swap,
}

impl Filesystem {
    pub const ROOT: &'static [Filesystem] = &[Filesystem::Btrfs, Filesystem::Ext4];

    pub const ALL: &'static [Filesystem] = &[
        Filesystem::Btrfs,
        Filesystem::Ext4,
        Filesystem::Fat32,
        Filesystem::Swap,
    ];

    #[must_use]
    pub fn label(self) -> &'static str {
        match self {
            Self::Btrfs => "btrfs",
            Self::Ext4 => "ext4",
            Self::Fat32 => "FAT32",
            Self::Swap => "swap",
        }
    }

    #[must_use]
    pub fn fstype(self) -> &'static str {
        match self {
            Self::Btrfs => "btrfs",
            Self::Ext4 => "ext4",
            Self::Fat32 => "vfat",
            Self::Swap => "swap",
        }
    }

    #[must_use]
    pub fn mounts(self) -> bool {
        self != Self::Swap
    }

    #[must_use]
    pub fn encrypts(self) -> bool {
        self != Self::Fat32
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Method {
    #[default]
    Erase,
    Alongside,
    Manual,
}

impl Method {
    pub const ALL: &'static [Method] = &[Method::Erase, Method::Alongside, Method::Manual];
}

#[derive(Clone, Debug)]
pub struct Storage {
    pub method: Method,
    pub target: Option<String>,
    pub filesystem: Filesystem,
    pub encrypt: bool,
    pub manual: Layout,
    pub zram: bool,
    pub passphrase: Secret,
    pub passphrase_confirm: Secret,
}

impl Default for Storage {
    fn default() -> Self {
        Self::new(Vec::new())
    }
}

impl Storage {
    pub const ZRAM_PERCENT: u8 = 50;

    #[must_use]
    pub fn new(disks: Vec<Disk>) -> Self {
        Self {
            target: disks
                .iter()
                .find(|disk| disk.is_editable())
                .map(|disk| disk.path.clone()),
            manual: Layout::new(disks),
            method: Method::default(),
            filesystem: Filesystem::default(),
            encrypt: false,
            zram: true,
            passphrase: Secret::new(),
            passphrase_confirm: Secret::new(),
        }
    }

    pub fn disks(&self) -> impl Iterator<Item = &Disk> {
        self.manual.disks().iter().map(DiskPlan::disk)
    }

    #[must_use]
    pub fn target(&self) -> Option<&Disk> {
        let target = self.target.as_deref()?;
        self.disks().find(|disk| disk.path == target)
    }

    pub fn layout(&self) -> Result<Layout, LayoutError> {
        match self.method {
            Method::Erase => {
                let disk = self.target().ok_or(LayoutError::NoDisk)?;
                Layout::erase(disk, self.filesystem, self.encrypt)
            }
            Method::Alongside => {
                let (index, free) = self.room_beside()?;
                let mut layout = Layout::new(self.disks().cloned().collect());
                layout.install_into(index, free, self.filesystem, self.encrypt)?;
                Ok(layout)
            }
            Method::Manual => Ok(self.manual.clone()),
        }
    }

    pub fn room_beside(&self) -> Result<(usize, Extent), LayoutError> {
        let target = self.target().ok_or(LayoutError::NoDisk)?;
        let index = self
            .disks()
            .position(|disk| disk.path == target.path)
            .ok_or(LayoutError::NoDisk)?;
        let pristine = Layout::new(vec![target.clone()]);
        let plan = &pristine.disks()[0];
        if !plan.takes_partitions() {
            return Err(LayoutError::NotGpt {
                disk: target.name.clone(),
                table: target.table.clone(),
            });
        }
        let free = plan
            .largest_free()
            .ok_or(LayoutError::NoRoom { free: ByteSize(0) })?;
        Ok((index, free))
    }

    #[must_use]
    pub fn encrypts(&self) -> bool {
        match self.method {
            Method::Erase | Method::Alongside => self.encrypt,
            Method::Manual => self.manual.encrypts(),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Amount {
    All,
    Percent(u8),
    Exact(ByteSize),
}

impl Amount {
    pub fn resolve(self, free: ByteSize) -> Result<ByteSize, LayoutError> {
        let wanted = match self {
            Self::All => free.bytes(),
            Self::Percent(percent) => (u128::from(free.bytes()) * u128::from(percent) / 100) as u64,
            Self::Exact(size) if size.bytes() > free.bytes() + ALIGNMENT => {
                return Err(LayoutError::NoRoom { free });
            }
            Self::Exact(size) => size.bytes().min(free.bytes()),
        };
        let aligned = wanted / ALIGNMENT * ALIGNMENT;
        if aligned == 0 {
            return Err(LayoutError::Tiny);
        }
        Ok(ByteSize(aligned))
    }
}

const UNITS: &[(&[&str], u64)] = &[
    (&["k", "kb", "kib"], 1024),
    (&["m", "mb", "mib"], ByteSize::MIB),
    (&["g", "gb", "gib"], ByteSize::GIB),
    (&["t", "tb", "tib"], ByteSize::TIB),
];

impl FromStr for Amount {
    type Err = LayoutError;

    fn from_str(text: &str) -> Result<Self, Self::Err> {
        let text = text.trim().to_ascii_lowercase();
        if matches!(text.as_str(), "" | "all" | "max" | "rest") {
            return Ok(Self::All);
        }
        if let Some(number) = text.strip_suffix('%') {
            return match number.trim().parse::<u8>() {
                Ok(percent @ 1..=100) => Ok(Self::Percent(percent)),
                _ => Err(LayoutError::BadAmount(AmountIssue::Percent)),
            };
        }
        let split = text
            .find(|ch: char| !(ch.is_ascii_digit() || ch == '.'))
            .unwrap_or(text.len());
        let (number, unit) = text.split_at(split);
        let value: f64 = number
            .parse()
            .map_err(|_| LayoutError::BadAmount(AmountIssue::Number))?;
        let unit = unit.trim();
        if unit.is_empty() {
            return Err(LayoutError::BadAmount(AmountIssue::NoUnit));
        }
        let scale = UNITS
            .iter()
            .find(|(names, _)| names.contains(&unit))
            .map(|(_, scale)| *scale)
            .ok_or(LayoutError::BadAmount(AmountIssue::Unit))?;
        Ok(Self::Exact(ByteSize((value * scale as f64) as u64)))
    }
}
