use std::path::{Path, PathBuf};

use files_media::{BackupFormat, Job, Order, Outcome};

use crate::support::{FakeDisks, disk, finish, pattern};

const CAPACITY: u64 = 12 << 20;

fn drive_content() -> Vec<u8> {
    let mut content = vec![0; CAPACITY as usize];
    content[..(3 << 20)].copy_from_slice(&pattern(3 << 20, 9));
    content[(9 << 20)..(9 << 20) + 1000].copy_from_slice(&pattern(1000, 4));
    content
}

fn back_up(folder: &Path, to: PathBuf, format: BackupFormat, overwrite: bool) -> Vec<String> {
    let disks = FakeDisks::new(folder, CAPACITY);
    std::fs::write(&disks.device, drive_content()).expect("the device is filled");
    let job = Job::start(
        Order::Backup {
            disk: disk(CAPACITY),
            to,
            format,
            overwrite,
        },
        disks.clone(),
    );
    assert_eq!(finish(&job), Outcome::Finished);
    disks.calls()
}

#[test]
fn raw_backup_matches_the_drive() {
    let folder = tempfile::tempdir().expect("a temporary folder");
    let to = folder.path().join("stick.img");
    let calls = back_up(folder.path(), to.clone(), BackupFormat::Raw, true);
    assert_eq!(
        std::fs::read(&to).expect("the backup exists"),
        drive_content()
    );
    assert_eq!(calls, ["release", "open Read"]);
}

#[test]
fn zstd_backup_decompresses_to_the_drive() {
    let folder = tempfile::tempdir().expect("a temporary folder");
    let to = folder.path().join("stick.img.zst");
    back_up(folder.path(), to.clone(), BackupFormat::Zstd, true);
    let saved = std::fs::read(&to).expect("the backup exists");
    assert!(saved.len() < drive_content().len() / 2);
    assert_eq!(
        zstd::decode_all(&saved[..]).expect("zstd decodes"),
        drive_content()
    );
}

#[test]
fn backup_without_overwrite_keeps_the_existing_file() {
    let folder = tempfile::tempdir().expect("a temporary folder");
    let to = folder.path().join("stick.img");
    std::fs::write(&to, b"keep me").expect("the existing file is written");
    back_up(folder.path(), to.clone(), BackupFormat::Raw, false);
    assert_eq!(std::fs::read(&to).expect("the old file exists"), b"keep me");
    let landed = std::fs::read_dir(folder.path())
        .expect("the folder lists")
        .flatten()
        .filter(|entry| entry.path() != to)
        .find(|entry| entry.file_name().to_string_lossy().starts_with("stick ("))
        .expect("the backup lands beside it");
    assert_eq!(
        std::fs::read(landed.path()).expect("the backup reads"),
        drive_content()
    );
}
