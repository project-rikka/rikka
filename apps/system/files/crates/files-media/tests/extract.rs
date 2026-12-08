use std::path::Path;

use files_media::{Error, Image, Job, Order, Outcome};

use crate::support::{FakeDisks, disk, finish, iso, pattern};

const CAPACITY: u64 = 64 << 20;

fn put(root: &Path, relative: &str, bytes: &[u8]) {
    let path = root.join(relative);
    std::fs::create_dir_all(path.parent().expect("a parent folder")).expect("folders exist");
    std::fs::write(path, bytes).expect("the file is written");
}

fn extracted(
    already_attached: bool,
    fill: impl FnOnce(&Path),
) -> (tempfile::TempDir, Outcome, Vec<String>, std::path::PathBuf) {
    let folder = tempfile::tempdir().expect("a temporary folder");
    let path = folder.path().join("windows.iso");
    std::fs::write(&path, iso("CCCOMA_X64FRE_EN-US_DV9", true)).expect("the image is written");
    let image = Image::inspect(&path).expect("the image is inspected");
    let disks = FakeDisks::new(folder.path(), CAPACITY);
    disks
        .image_already_attached
        .store(already_attached, std::sync::atomic::Ordering::Relaxed);
    fill(&disks.image_root);
    let job = Job::start(
        Order::Write {
            image,
            disk: disk(CAPACITY),
            verify: true,
        },
        disks.clone(),
    );
    let outcome = finish(&job);
    let calls = disks.calls();
    let target = disks.target_root.clone();
    (folder, outcome, calls, target)
}

#[test]
fn uefi_iso_is_copied_onto_fresh_fat32_and_verified() {
    let setup = pattern(3 << 20, 1);
    let boot = pattern(5000, 2);
    let (_folder, outcome, calls, target) = extracted(false, |root| {
        put(root, "EFI/BOOT/BOOTX64.EFI", &boot);
        put(root, "sources/boot.wim", &setup);
        put(root, "setup.exe", b"MZ");
    });
    assert_eq!(outcome, Outcome::Finished);
    assert_eq!(
        std::fs::read(target.join("EFI/BOOT/BOOTX64.EFI")).expect("the loader landed"),
        boot
    );
    assert_eq!(
        std::fs::read(target.join("sources/boot.wim")).expect("the wim landed"),
        setup
    );
    assert_eq!(
        calls,
        [
            "attach",
            "mount image",
            "format GPT FAT32 CCCOMA_X64F",
            "mount target",
            "unmount target",
            "mount target",
            "detach",
        ]
    );
}

#[test]
fn image_mounted_by_the_person_stays_mounted() {
    let (_folder, outcome, calls, _) = extracted(true, |root| {
        put(root, "efi/boot/bootx64.efi", b"loader");
    });
    assert_eq!(outcome, Outcome::Finished);
    assert!(!calls.iter().any(|call| call == "detach"));
}

#[test]
fn iso_without_uefi_loader_is_refused_before_formatting() {
    let (_folder, outcome, calls, _) = extracted(false, |root| put(root, "setup.exe", b"MZ"));
    assert_eq!(outcome, Outcome::Failed(Error::NoBootLoader));
    assert_eq!(calls, ["attach", "mount image", "detach"]);
}

#[test]
fn files_beyond_fat32_limit_are_refused_unless_splittable() {
    let (_folder, outcome, calls, _) = extracted(false, |root| {
        put(root, "efi/boot/bootx64.efi", b"loader");
        let huge = std::fs::File::create(root.join("huge.bin")).expect("the file is created");
        huge.set_len(5 << 30).expect("the sparse file grows");
    });
    assert_eq!(
        outcome,
        Outcome::Failed(Error::TooLargeForFat32 {
            name: "huge.bin".to_owned(),
        })
    );
    assert!(!calls.iter().any(|call| call.starts_with("format")));
}
