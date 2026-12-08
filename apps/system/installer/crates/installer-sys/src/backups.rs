use installer_core::Disk;
use rikka_backup::EXTENSION;

use crate::{command::Command, host::Host};

pub const DRIVES: &str = "/run/rikka-installer/drives";

const SEARCH_DEPTH: &str = "4";

const MOUNTABLE: &[(&str, &str)] = &[
    ("btrfs", "btrfs"),
    ("exfat", "exfat"),
    ("ext4", "ext4"),
    ("f2fs", "f2fs"),
    ("ntfs", "ntfs3"),
    ("vfat", "vfat"),
    ("xfs", "xfs"),
];

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FoundBackup {
    pub path: String,
    pub drive: String,
}

pub fn find_backups(host: &dyn Host, disks: &[Disk]) -> Vec<FoundBackup> {
    let mounted = mounted_drives(host);
    disks
        .iter()
        .filter(|disk| !disk.in_use)
        .flat_map(|disk| disk.partitions.iter())
        .filter_map(|partition| {
            let filesystem = partition.filesystem.as_deref()?;
            let (_, kernel) = MOUNTABLE.iter().find(|(name, _)| *name == filesystem)?;
            let short = partition.node.rsplit('/').next()?;
            let drive = match partition.label.is_empty() {
                true => short.to_owned(),
                false => partition.label.clone(),
            };
            Some((
                partition.node.as_str(),
                *kernel,
                format!("{DRIVES}/{short}"),
                drive,
            ))
        })
        .flat_map(|(node, kernel, at, drive)| {
            if !mounted.contains(&at) && !mount_read_only(host, node, kernel, &at) {
                return Vec::new();
            }
            search(host, &at)
                .into_iter()
                .map(|path| FoundBackup {
                    path,
                    drive: drive.clone(),
                })
                .collect()
        })
        .collect()
}

pub(crate) fn mounted_drives(host: &dyn Host) -> Vec<String> {
    let listing = host.capture(&Command::new("findmnt").args([
        "--list",
        "--noheadings",
        "--output",
        "TARGET",
    ]));
    match listing {
        Ok(listing) => {
            let mut drives: Vec<String> = listing
                .lines()
                .map(str::trim)
                .filter(|target| target.starts_with(&format!("{DRIVES}/")))
                .map(str::to_owned)
                .collect();
            drives.sort_by(|left, right| right.cmp(left));
            drives
        }
        Err(error) => {
            tracing::warn!("failed to list mounts: {error}");
            Vec::new()
        }
    }
}

fn mount_read_only(host: &dyn Host, node: &str, kernel: &str, at: &str) -> bool {
    if let Err(error) = host.mkdir(at, 0o700) {
        tracing::warn!("failed to make {at}: {error}");
        return false;
    }
    match host.run(&Command::new("mount").args(["-t", kernel, "-o", "ro", node, at])) {
        Ok(_) => true,
        Err(error) => {
            tracing::info!("not searching {node} for backups: {error}");
            false
        }
    }
}

fn search(host: &dyn Host, at: &str) -> Vec<String> {
    let command = Command::new("find").args([
        at,
        "-maxdepth",
        SEARCH_DEPTH,
        "-type",
        "f",
        "-name",
        &format!("*.{EXTENSION}"),
    ]);
    match host.execute(&command, &mut |_| {}) {
        Ok(found) => {
            let mut paths: Vec<String> = found
                .stdout
                .lines()
                .map(str::trim)
                .filter(|path| !path.is_empty())
                .map(str::to_owned)
                .collect();
            paths.sort();
            paths
        }
        Err(error) => {
            tracing::info!("failed to search {at} for backups: {error}");
            Vec::new()
        }
    }
}
