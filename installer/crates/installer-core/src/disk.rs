use std::fmt;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Disk {
    pub name: String,
    pub path: String,
    pub size: ByteSize,
    pub model: String,
    pub kind: DiskKind,
    pub removable: bool,
    pub read_only: bool,
    pub in_use: bool,
    pub sector_size: u64,
    pub table: Table,
    pub partitions: Vec<Partition>,
}

impl Disk {
    pub const GPT_ENTRY_BYTES: u64 = 16 * 1024;

    #[must_use]
    pub fn model_or_kind(&self) -> &str {
        match self.model.is_empty() {
            true => self.kind.label(),
            false => &self.model,
        }
    }

    #[must_use]
    pub fn facts<'a>(&'a self, table: &'a str) -> Vec<&'a str> {
        let mut facts = vec![self.kind.label(), table];
        if self.in_use {
            facts.push("in use");
        }
        if self.read_only {
            facts.push("read-only");
        }
        facts
    }

    #[must_use]
    pub fn is_editable(&self) -> bool {
        !self.read_only && !self.in_use
    }

    #[must_use]
    pub fn partition_node(&self, number: u32) -> String {
        if self.path.ends_with(|ch: char| ch.is_ascii_digit()) {
            format!("{}p{number}", self.path)
        } else {
            format!("{}{number}", self.path)
        }
    }

    #[must_use]
    pub fn fresh_usable(&self) -> Extent {
        let sector = self.sector_size.max(512);
        let first = 2 * sector + Self::GPT_ENTRY_BYTES;
        let last = self
            .size
            .bytes()
            .saturating_sub(sector + Self::GPT_ENTRY_BYTES);
        Extent::between(first, last)
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Table {
    Gpt { usable: Extent },
    Foreign { label: String },
    Blank,
}

impl Table {
    #[must_use]
    pub fn label(&self) -> &str {
        match self {
            Self::Gpt { .. } => "GPT",
            Self::Foreign { label } if label == "dos" => "MBR",
            Self::Foreign { label } => label,
            Self::Blank => "empty",
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Partition {
    pub number: u32,
    pub node: String,
    pub extent: Extent,
    pub kind: PartitionType,
    pub filesystem: Option<String>,
    pub label: String,
}

impl Partition {
    #[must_use]
    pub fn describe(&self) -> String {
        match (&self.filesystem, self.label.is_empty()) {
            (Some(filesystem), false) => format!("{filesystem} \"{}\"", self.label),
            (Some(filesystem), true) => filesystem.clone(),
            (None, _) => self.kind.label().to_owned(),
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Extent {
    pub start: u64,
    pub size: u64,
}

impl Extent {
    #[must_use]
    pub const fn new(start: u64, size: u64) -> Self {
        Self { start, size }
    }

    #[must_use]
    pub const fn between(start: u64, end: u64) -> Self {
        Self {
            start,
            size: end.saturating_sub(start),
        }
    }

    #[must_use]
    pub const fn end(self) -> u64 {
        self.start + self.size
    }

    #[must_use]
    pub const fn contains(self, other: Extent) -> bool {
        other.start >= self.start && other.end() <= self.end()
    }

    #[must_use]
    pub fn aligned(self, alignment: u64) -> Self {
        let start = self.start.next_multiple_of(alignment);
        let end = self.end() / alignment * alignment;
        Self::between(start, end)
    }

    #[must_use]
    pub const fn length(self) -> ByteSize {
        ByteSize(self.size)
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum PartitionType {
    Esp,
    Xbootldr,
    Swap,
    LinuxRoot,
    LinuxHome,
    LinuxFilesystem,
    Luks,
    MicrosoftReserved,
    MicrosoftData,
    WindowsRecovery,
    Other(String),
}

const GPT_TYPES: &[(&str, PartitionType)] = &[
    ("C12A7328-F81F-11D2-BA4B-00A0C93EC93B", PartitionType::Esp),
    (
        "BC13C2FF-59E6-4262-A352-B275FD6F7172",
        PartitionType::Xbootldr,
    ),
    ("0657FD6D-A4AB-43C4-84E5-0933C84B4F4F", PartitionType::Swap),
    (
        "4F68BCE3-E8CD-4DB1-96E7-FBCAF984B709",
        PartitionType::LinuxRoot,
    ),
    (
        "933AC7E1-2EB4-4F13-B844-0E14E2AEF915",
        PartitionType::LinuxHome,
    ),
    (
        "0FC63DAF-8483-4772-8E79-3D69D8477DE4",
        PartitionType::LinuxFilesystem,
    ),
    ("CA7D7CCB-63ED-4C53-861C-1742536059CC", PartitionType::Luks),
    (
        "E3C9E316-0B5C-4DB8-817D-F92DF00215AE",
        PartitionType::MicrosoftReserved,
    ),
    (
        "EBD0A0A2-B9E5-4433-87C0-68B6B72699C7",
        PartitionType::MicrosoftData,
    ),
    (
        "DE94BBA4-06D1-4D40-A16A-BFD50179D6AC",
        PartitionType::WindowsRecovery,
    ),
];

const MBR_TYPES: &[(&str, PartitionType)] = &[
    ("ef", PartitionType::Esp),
    ("82", PartitionType::Swap),
    ("83", PartitionType::LinuxFilesystem),
    ("7", PartitionType::MicrosoftData),
    ("27", PartitionType::WindowsRecovery),
];

impl PartitionType {
    #[must_use]
    pub fn from_gpt(guid: &str) -> Self {
        GPT_TYPES
            .iter()
            .find(|(known, _)| known.eq_ignore_ascii_case(guid))
            .map_or_else(|| Self::Other(guid.to_owned()), |(_, kind)| kind.clone())
    }

    #[must_use]
    pub fn from_mbr(code: &str) -> Self {
        let code = code.trim_start_matches("0x").trim_start_matches('0');
        MBR_TYPES
            .iter()
            .find(|(known, _)| known.eq_ignore_ascii_case(code))
            .map_or_else(|| Self::Other(code.to_owned()), |(_, kind)| kind.clone())
    }

    #[must_use]
    pub fn gpt_code(&self) -> Option<&'static str> {
        match self {
            Self::Esp => Some("ef00"),
            Self::Xbootldr => Some("ea00"),
            Self::Swap => Some("8200"),
            Self::LinuxRoot => Some("8304"),
            Self::LinuxHome => Some("8302"),
            Self::LinuxFilesystem => Some("8300"),
            Self::Luks => Some("8309"),
            Self::MicrosoftReserved => Some("0c01"),
            Self::MicrosoftData => Some("0700"),
            Self::WindowsRecovery => Some("2700"),
            Self::Other(_) => None,
        }
    }

    #[must_use]
    pub fn label(&self) -> &'static str {
        match self {
            Self::Esp => "EFI system",
            Self::Xbootldr => "Linux extended boot",
            Self::Swap => "Linux swap",
            Self::LinuxRoot => "Linux root",
            Self::LinuxHome => "Linux home",
            Self::LinuxFilesystem => "Linux filesystem",
            Self::Luks => "LUKS",
            Self::MicrosoftReserved => "Microsoft reserved",
            Self::MicrosoftData => "Basic data",
            Self::WindowsRecovery => "Windows recovery",
            Self::Other(_) => "Unknown",
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum DiskKind {
    Nvme,
    Ssd,
    Rotational,
    Removable,
    Virtual,
    #[default]
    Unknown,
}

impl DiskKind {
    #[must_use]
    pub fn label(self) -> &'static str {
        match self {
            Self::Nvme => "NVMe",
            Self::Ssd => "SSD",
            Self::Rotational => "HDD",
            Self::Removable => "Removable",
            Self::Virtual => "Virtual",
            Self::Unknown => "Disk",
        }
    }

    #[must_use]
    pub fn trims(self) -> bool {
        matches!(self, Self::Nvme | Self::Ssd | Self::Virtual)
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord)]
pub struct ByteSize(pub u64);

impl ByteSize {
    pub const MIB: u64 = 1024 * 1024;
    pub const GIB: u64 = 1024 * ByteSize::MIB;
    pub const TIB: u64 = 1024 * ByteSize::GIB;

    #[must_use]
    pub const fn from_gib(gib: u64) -> Self {
        Self(gib * Self::GIB)
    }

    #[must_use]
    pub const fn from_mib(mib: u64) -> Self {
        Self(mib * Self::MIB)
    }

    #[must_use]
    pub const fn bytes(self) -> u64 {
        self.0
    }
}

impl fmt::Display for ByteSize {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        const UNITS: [&str; 5] = ["B", "K", "M", "G", "T"];
        let mut value = self.0 as f64;
        let mut unit = 0;
        while value >= 1024.0 && unit + 1 < UNITS.len() {
            value /= 1024.0;
            unit += 1;
        }
        if unit == 0 {
            write!(f, "{}B", self.0)
        } else {
            write!(f, "{value:.1}{}", UNITS[unit])
        }
    }
}
