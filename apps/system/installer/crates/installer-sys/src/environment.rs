use installer_core::{ByteSize, Catalog, FALLBACK_RELEASE, Gpu, stable_release};

use crate::{
    command::Command,
    host::{Host, Mode},
    probe,
};

pub const LIVE_LOCK: &str = "/etc/rikka/live/flake.lock";

#[derive(Clone, Debug)]
pub struct Environment {
    pub uefi: bool,
    pub euid: u32,
    pub release: String,
    pub memory: ByteSize,
    pub timezone: String,
    pub missing: Vec<&'static str>,
    pub gpus: Vec<Gpu>,
    pub catalog: Result<Catalog, String>,
    pub lock: Option<String>,
    pub mode: Mode,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Blocker {
    NotUefi,
    NotRoot,
    MissingTools(Vec<&'static str>),
    LowMemory(ByteSize),
    NoCatalog(String),
}

impl Blocker {
    #[must_use]
    pub fn is_fatal(&self) -> bool {
        matches!(self, Self::NotUefi | Self::NotRoot | Self::MissingTools(_))
    }
}

const REQUIRED: &[&str] = &[
    "btrfs",
    "cryptsetup",
    "find",
    "findmnt",
    "lsblk",
    "mkfs.btrfs",
    "mkfs.ext4",
    "mkfs.fat",
    "mkswap",
    "mount",
    "nix",
    "nixos-generate-config",
    "nixos-install",
    "sfdisk",
    "sgdisk",
    "swapoff",
    "swapon",
    "sync",
    "udevadm",
    "umount",
    "wipefs",
];

const MEMORY_FLOOR: ByteSize = ByteSize::from_gib(2);

impl Environment {
    #[must_use]
    pub fn probe(host: &dyn Host) -> Self {
        Self {
            uefi: host.exists("/sys/firmware/efi"),
            euid: host.euid(),
            release: release(host),
            memory: memory(host),
            timezone: timezone(host),
            missing: REQUIRED
                .iter()
                .copied()
                .filter(|tool| !host.which(tool))
                .collect(),
            gpus: probe::graphics(host),
            catalog: probe::catalog(host).map_err(|error| error.to_string()),
            lock: host
                .exists(LIVE_LOCK)
                .then(|| host.read(LIVE_LOCK))
                .transpose()
                .unwrap_or_else(|error| {
                    tracing::warn!("ignoring the live medium's flake lock: {error}");
                    None
                }),
            mode: host.mode(),
        }
    }

    #[must_use]
    pub fn blockers(&self) -> Vec<Blocker> {
        let mut blockers = Vec::new();
        if !self.uefi {
            blockers.push(Blocker::NotUefi);
        }
        if self.mode.is_live() && self.euid != 0 {
            blockers.push(Blocker::NotRoot);
        }
        if !self.missing.is_empty() {
            blockers.push(Blocker::MissingTools(self.missing.clone()));
        }
        if self.memory < MEMORY_FLOOR {
            blockers.push(Blocker::LowMemory(self.memory));
        }
        if let Err(reason) = &self.catalog {
            blockers.push(Blocker::NoCatalog(reason.clone()));
        }
        blockers
    }
}

fn release(host: &dyn Host) -> String {
    host.run(&Command::new("nixos-version"))
        .ok()
        .and_then(|output| stable_release(&output.stdout))
        .unwrap_or_else(|| FALLBACK_RELEASE.to_owned())
}

fn timezone(host: &dyn Host) -> String {
    host.run(&Command::new("timedatectl").args(["show", "--property=Timezone", "--value"]))
        .ok()
        .map(|output| output.stdout.trim().to_owned())
        .filter(|zone| zone.contains('/') || zone == "UTC")
        .unwrap_or_else(|| "UTC".to_owned())
}

fn memory(host: &dyn Host) -> ByteSize {
    let Ok(meminfo) = host.read("/proc/meminfo") else {
        return ByteSize(0);
    };
    meminfo
        .lines()
        .find_map(|line| line.strip_prefix("MemTotal:"))
        .and_then(|value| value.split_whitespace().next())
        .and_then(|kib| kib.parse::<u64>().ok())
        .map_or(ByteSize(0), |kib| ByteSize(kib * 1024))
}
