use std::collections::{HashMap, HashSet};
use std::ffi::OsStr;
use std::os::unix::ffi::OsStrExt;
use std::path::{Path, PathBuf};

use rikka_bus::ManagedObjects;
use rikka_bus::Properties;

use crate::disk::{Disk, DiskId, Job, Survey};
use crate::volume::{self, Actions, Content, DriveKind, Volume, VolumeId};

pub(crate) const BLOCK: &str = "org.freedesktop.UDisks2.Block";
pub(crate) const FILESYSTEM: &str = "org.freedesktop.UDisks2.Filesystem";
pub(crate) const ENCRYPTED: &str = "org.freedesktop.UDisks2.Encrypted";
pub(crate) const LOOP: &str = "org.freedesktop.UDisks2.Loop";
const DRIVE: &str = "org.freedesktop.UDisks2.Drive";
const PARTITION: &str = "org.freedesktop.UDisks2.Partition";
const PARTITION_TABLE: &str = "org.freedesktop.UDisks2.PartitionTable";
const SWAPSPACE: &str = "org.freedesktop.UDisks2.Swapspace";
const JOB: &str = "org.freedesktop.UDisks2.Job";

const DEFAULT_SECTOR: u32 = 512;
const USER_MEDIA: &[&str] = &["/run/media", "/media"];
const MEMBER_USAGE: &str = "raid";

const RESERVED: &[&str] = &[
    "c12a7328-f81f-11d2-ba4b-00a0c93ec93b",
    "21686148-6449-6e6f-744e-656564454649",
    "e3c9e316-0b5c-4db8-817d-f92df00215ae",
    "de94bba4-06d1-4d40-a16a-bfd50179d6ac",
    "0xef",
    "0xee",
];

#[derive(Debug, Default)]
pub(crate) struct Release {
    pub(crate) system: bool,
    pub(crate) mounted: Vec<String>,
    pub(crate) unlocked: Vec<String>,
}

pub(crate) fn survey(objects: &ManagedObjects) -> Survey {
    let busy = system_use(objects);
    let disks = disks(objects, &busy);
    let volumes = volumes(objects, &disks, &busy);
    Survey {
        volumes,
        disks,
        jobs: jobs(objects),
    }
}

fn disks(objects: &ManagedObjects, busy: &HashSet<String>) -> Vec<Disk> {
    let mut disks: Vec<Disk> = objects
        .implementing(BLOCK)
        .filter_map(|(path, block)| disk(objects, path, block, busy))
        .collect();
    disks.sort_by(|one, other| {
        volume::device_order((one.kind, &one.device), (other.kind, &other.device))
    });
    disks
}

fn disk(
    objects: &ManagedObjects,
    path: &str,
    block: &Properties,
    busy: &HashSet<String>,
) -> Option<Disk> {
    if objects.get(path, PARTITION).is_some()
        || block_backing(block).is_some()
        || block.boolean("HintIgnore").unwrap_or(false)
    {
        return None;
    }
    let drive = drive_of(objects, block)?;
    if !has_media(drive) {
        return None;
    }
    let size = block.uint64("Size").filter(|size| *size > 0)?;
    let tree = subtree(objects, path);
    let label = tree.iter().find_map(|each| label_of(objects, each));
    Some(Disk {
        id: DiskId(path.to_owned()),
        device: device_node(block),
        name: drive_name(drive),
        label,
        size,
        sector: sector_of(block),
        kind: kind_of(Some(drive)),
        read_only: block.boolean("ReadOnly").unwrap_or(false),
        holds_system: tree.iter().any(|each| busy.contains(each)),
    })
}

fn volumes(objects: &ManagedObjects, disks: &[Disk], busy: &HashSet<String>) -> Vec<Volume> {
    let unlocked = cleartext_devices(objects);
    let mut volumes: Vec<Volume> = objects
        .implementing(BLOCK)
        .filter_map(|(path, block)| volume(objects, path, block, &unlocked, disks, busy))
        .collect();
    volume::ordered(&mut volumes);
    volumes
}

fn cleartext_devices(objects: &ManagedObjects) -> HashMap<String, String> {
    objects
        .implementing(BLOCK)
        .filter_map(|(path, block)| Some((block_backing(block)?, path.to_owned())))
        .collect()
}

fn volume(
    objects: &ManagedObjects,
    path: &str,
    block: &Properties,
    unlocked: &HashMap<String, String>,
    disks: &[Disk],
    busy: &HashSet<String>,
) -> Option<Volume> {
    if block.boolean("HintIgnore").unwrap_or(false) {
        return None;
    }
    let image = objects.get(path, LOOP);
    if let Some(image) = image
        && image.uint64("SetupByUID").unwrap_or(0) != u64::from(current_uid())
    {
        return None;
    }
    let filesystem = objects.get(path, FILESYSTEM);
    let locked = objects.get(path, ENCRYPTED).is_some() && !unlocked.contains_key(path);
    let content = match block.string_ref("IdUsage") {
        Some("filesystem") if filesystem.is_some() => {
            Content::Filesystem(block.string("IdType").unwrap_or_default())
        }
        Some("crypto") if locked => Content::Locked,
        None | Some("") if !busy.contains(path) && is_blank(objects, path, disks) => {
            Content::Unformatted
        }
        _ => return None,
    };
    if reserved(objects, path) {
        return None;
    }

    let mount = filesystem.and_then(mount_point).filter(|_| !locked);
    if mount.as_deref().is_some_and(volume::is_reserved) {
        return None;
    }

    let drive = drive_of(objects, block);
    let kind = if image.is_some() {
        DriveKind::Image
    } else {
        kind_of(drive)
    };
    let ejectable = image.is_some()
        || drive.is_some_and(|drive| {
            drive.boolean("Ejectable").unwrap_or(false)
                || (drive.boolean("Removable").unwrap_or(false)
                    && drive.boolean("CanPowerOff").unwrap_or(false))
        });
    let media = drive.is_none_or(has_media);
    let is_root = mount.as_deref() == Some(Path::new("/"));
    let disk_path = disk_of(objects, path, block, disks);
    let disk = disk_path
        .as_deref()
        .and_then(|disk_path| disks.iter().find(|disk| disk.id.as_str() == disk_path));
    let whole = disk_path.as_deref() == Some(path);
    let raw = raw_block(objects, path);
    let raw_in_use = subtree(objects, &raw)
        .iter()
        .any(|each| busy.contains(each));
    let disk_formattable =
        disk.is_some_and(|disk| !disk.read_only && disk.kind != DriveKind::Optical);

    Some(Volume {
        id: VolumeId(path.to_owned()),
        device: device_node(block),
        label: block
            .string_ref("IdLabel")
            .filter(|label| !label.is_empty())
            .map(ToOwned::to_owned),
        drive: drive.and_then(drive_name),
        disk: disk.map(|disk| disk.id.clone()),
        raw: VolumeId(raw),
        size: block.uint64("Size").unwrap_or(0),
        sector: disk.map_or_else(|| sector_of(block), |disk| disk.sector),
        kind,
        is_root,
        actions: Actions {
            mount: !locked && mount.is_none() && filesystem.is_some() && media,
            unmount: mount.is_some() && !is_root,
            eject: ejectable,
            unlock: locked,
            lock: block_backing(block).is_some(),
            format: disk_formattable && !whole && !raw_in_use && !is_root,
            whole_disk: disk.is_some_and(Disk::is_writable),
        },
        content,
        mount,
    })
}

fn is_blank(objects: &ManagedObjects, path: &str, disks: &[Disk]) -> bool {
    if objects.get(path, FILESYSTEM).is_some()
        || objects.get(path, ENCRYPTED).is_some()
        || objects.get(path, PARTITION_TABLE).is_some()
        || objects.get(path, LOOP).is_some()
    {
        return false;
    }
    if let Some(partition) = objects.get(path, PARTITION) {
        return !partition.boolean("IsContainer").unwrap_or(false)
            && partition.uint64("Size").unwrap_or(0) > 0;
    }
    disks
        .iter()
        .any(|disk| disk.id.as_str() == path && disk.kind != DriveKind::Optical)
}

fn disk_of(
    objects: &ManagedObjects,
    path: &str,
    block: &Properties,
    disks: &[Disk],
) -> Option<String> {
    if let Some(table) = objects
        .get(path, PARTITION)
        .and_then(|partition| partition.object_path("Table"))
    {
        return Some(table.to_owned());
    }
    if let Some(backing) = block_backing(block) {
        let backing_block = objects.get(&backing, BLOCK)?;
        return disk_of(objects, &backing, backing_block, disks);
    }
    disks
        .iter()
        .any(|disk| disk.id.as_str() == path)
        .then(|| path.to_owned())
}

pub(crate) fn raw_block(objects: &ManagedObjects, path: &str) -> String {
    objects
        .get(path, BLOCK)
        .and_then(block_backing)
        .unwrap_or_else(|| path.to_owned())
}

pub(crate) fn subtree(objects: &ManagedObjects, root: &str) -> Vec<String> {
    let mut tree = vec![root.to_owned()];
    tree.extend(
        objects
            .implementing(PARTITION)
            .filter(|(_, partition)| partition.object_path("Table") == Some(root))
            .map(|(path, _)| path.to_owned()),
    );
    let cleartext: Vec<String> = objects
        .implementing(BLOCK)
        .filter(|(_, block)| block_backing(block).is_some_and(|backing| tree.contains(&backing)))
        .map(|(path, _)| path.to_owned())
        .collect();
    tree.extend(cleartext);
    tree
}

pub(crate) fn release(objects: &ManagedObjects, root: &str) -> Release {
    let tree = subtree(objects, root);
    let busy = system_use(objects);
    let mut release = Release {
        system: tree.iter().any(|each| busy.contains(each)),
        ..Release::default()
    };
    for each in &tree {
        if objects
            .get(each, FILESYSTEM)
            .is_some_and(|filesystem| mount_point(filesystem).is_some())
        {
            release.mounted.push(each.clone());
        }
        if let Some(backing) = objects.get(each, BLOCK).and_then(block_backing) {
            release.unlocked.push(backing);
        }
    }
    release
}

fn system_use(objects: &ManagedObjects) -> HashSet<String> {
    let mounted_elsewhere = |path: &str| {
        objects.get(path, FILESYSTEM).is_some_and(|filesystem| {
            mount_points(filesystem)
                .iter()
                .any(|at| !USER_MEDIA.iter().any(|root| at.starts_with(root)))
        })
    };
    let system_uuids: HashSet<&str> = objects
        .implementing(BLOCK)
        .filter(|(path, _)| mounted_elsewhere(path))
        .filter_map(|(_, block)| block.string_ref("IdUUID"))
        .filter(|uuid| !uuid.is_empty())
        .collect();
    let opened: HashSet<String> = objects
        .implementing(BLOCK)
        .filter_map(|(_, block)| block_backing(block))
        .collect();
    objects
        .implementing(BLOCK)
        .filter(|(path, block)| {
            let swapping = objects
                .get(path, SWAPSPACE)
                .is_some_and(|swap| swap.boolean("Active").unwrap_or(false));
            let member = block.string_ref("IdUsage") == Some(MEMBER_USAGE)
                || block.object_path("MDRaidMember").is_some();
            let shares_system = block
                .string_ref("IdUUID")
                .is_some_and(|uuid| system_uuids.contains(uuid));
            let held = !opened.contains(*path) && has_holders(block);
            mounted_elsewhere(path) || swapping || member || shares_system || held
        })
        .map(|(path, _)| path.to_owned())
        .collect()
}

fn has_holders(block: &Properties) -> bool {
    sysfs_node(block)
        .and_then(|node| std::fs::read_dir(format!("{node}/holders")).ok())
        .is_some_and(|mut holders| holders.next().is_some())
}

pub(crate) fn probed(objects: &ManagedObjects, path: &str) -> Option<bool> {
    let block = objects.get(path, BLOCK)?;
    if objects.get(path, FILESYSTEM).is_some() {
        return Some(true);
    }
    match block.string_ref("IdUsage") {
        None | Some("") => None,
        Some(_) => Some(false),
    }
}

pub(crate) fn label_of(objects: &ManagedObjects, path: &str) -> Option<String> {
    objects
        .get(path, BLOCK)?
        .string("IdLabel")
        .filter(|label| !label.is_empty())
}

pub(crate) fn is_image(objects: &ManagedObjects, path: &str) -> bool {
    objects.get(path, LOOP).is_some()
}

pub(crate) fn image_backed_by(objects: &ManagedObjects, file: &Path, uid: u32) -> Option<String> {
    objects
        .implementing(LOOP)
        .find(|(path, image)| {
            image.uint64("SetupByUID") == Some(u64::from(uid))
                && image
                    .value::<Vec<u8>>("BackingFile")
                    .and_then(|bytes| path_of(&bytes))
                    .is_some_and(|backing| backing == file)
                && objects.get(path, FILESYSTEM).is_some()
        })
        .map(|(path, _)| path.to_owned())
}

fn jobs(objects: &ManagedObjects) -> Vec<Job> {
    objects
        .implementing(JOB)
        .map(|(_, job)| Job {
            blocks: job.object_paths("Objects").unwrap_or_default(),
            fraction: job
                .boolean("ProgressValid")
                .unwrap_or(false)
                .then(|| job.double("Progress"))
                .flatten(),
        })
        .collect()
}

pub(crate) fn drive_path(objects: &ManagedObjects, block: &str) -> Option<String> {
    objects
        .get(block, BLOCK)?
        .object_path("Drive")
        .map(ToOwned::to_owned)
}

pub(crate) fn is_ejectable(objects: &ManagedObjects, drive: &str) -> bool {
    objects
        .get(drive, DRIVE)
        .is_some_and(|drive| drive.boolean("Ejectable").unwrap_or(false))
}

pub(crate) fn backing_path(objects: &ManagedObjects, block: &str) -> Option<String> {
    block_backing(objects.get(block, BLOCK)?)
}

pub(crate) fn mounted_at(objects: &ManagedObjects, block: &str) -> Option<PathBuf> {
    mount_point(objects.get(block, FILESYSTEM)?)
}

fn block_backing(block: &Properties) -> Option<String> {
    block
        .object_path("CryptoBackingDevice")
        .map(ToOwned::to_owned)
}

fn reserved(objects: &ManagedObjects, path: &str) -> bool {
    objects.get(path, PARTITION).is_some_and(|partition| {
        partition
            .string_ref("Type")
            .is_some_and(|kind| RESERVED.contains(&kind.to_lowercase().as_str()))
    })
}

fn drive_of<'a>(objects: &'a ManagedObjects, block: &Properties) -> Option<&'a Properties> {
    objects.get(block.object_path("Drive")?, DRIVE)
}

fn has_media(drive: &Properties) -> bool {
    !drive.boolean("MediaRemovable").unwrap_or(false)
        || drive.boolean("MediaAvailable").unwrap_or(false)
}

fn kind_of(drive: Option<&Properties>) -> DriveKind {
    let Some(drive) = drive else {
        return DriveKind::Internal;
    };
    let optical_media = drive
        .strings("MediaCompatibility")
        .is_some_and(|media| media.iter().any(|media| media.starts_with("optical")));
    if drive.boolean("Optical").unwrap_or(false) || optical_media {
        return DriveKind::Optical;
    }
    let bus = drive.string_ref("ConnectionBus").unwrap_or_default();
    if drive.boolean("Removable").unwrap_or(false) || matches!(bus, "usb" | "sdio" | "ieee1394") {
        return DriveKind::Removable;
    }
    DriveKind::Internal
}

fn drive_name(drive: &Properties) -> Option<String> {
    let name = [drive.string_ref("Vendor"), drive.string_ref("Model")]
        .into_iter()
        .flatten()
        .filter(|part| !part.is_empty())
        .collect::<Vec<&str>>()
        .join(" ");
    (!name.is_empty()).then_some(name)
}

fn device_node(block: &Properties) -> PathBuf {
    ["PreferredDevice", "Device"]
        .into_iter()
        .find_map(|key| path_of(&block.value::<Vec<u8>>(key)?))
        .unwrap_or_default()
}

fn sysfs_node(block: &Properties) -> Option<String> {
    let number = block.uint64("DeviceNumber")?;
    Some(format!(
        "/sys/dev/block/{}:{}",
        rustix::fs::major(number),
        rustix::fs::minor(number)
    ))
}

fn sector_of(block: &Properties) -> u32 {
    let Some(node) = sysfs_node(block) else {
        return DEFAULT_SECTOR;
    };
    ["queue/logical_block_size", "../queue/logical_block_size"]
        .into_iter()
        .find_map(|leaf| std::fs::read_to_string(format!("{node}/{leaf}")).ok())
        .and_then(|size| size.trim().parse().ok())
        .unwrap_or(DEFAULT_SECTOR)
}

fn mount_point(filesystem: &Properties) -> Option<PathBuf> {
    mount_points(filesystem).into_iter().next()
}

fn mount_points(filesystem: &Properties) -> Vec<PathBuf> {
    filesystem
        .list::<Vec<u8>>("MountPoints")
        .unwrap_or_default()
        .into_iter()
        .filter_map(|point| path_of(&point))
        .collect()
}

fn path_of(bytes: &[u8]) -> Option<PathBuf> {
    let bytes = bytes.strip_suffix(b"\0").unwrap_or(bytes);
    (!bytes.is_empty()).then(|| PathBuf::from(OsStr::from_bytes(bytes)))
}

pub(crate) fn current_uid() -> u32 {
    rustix::process::getuid().as_raw()
}
