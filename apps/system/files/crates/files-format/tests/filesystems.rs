use files_format::{FileSystem, GIB, KIB, LabelError, MIB, Scheme, TIB};

const SECTOR: u32 = 512;

#[test]
fn suggestion_follows_windows_sizes() {
    let cases = [
        (16 * GIB, None, FileSystem::Fat32),
        (32 * GIB, None, FileSystem::Fat32),
        (64 * GIB, None, FileSystem::ExFat),
        (64 * GIB, Some(FileSystem::Ntfs), FileSystem::Ntfs),
        (20 * MIB, Some(FileSystem::Xfs), FileSystem::ExFat),
    ];
    for (size, current, expected) in cases {
        assert_eq!(
            FileSystem::suggested(size, SECTOR, current),
            expected,
            "{size} bytes, current {current:?}"
        );
    }
}

#[test]
fn default_clusters_match_windows() {
    let cases = [
        (FileSystem::Fat32, 4 * GIB, Some(4 * KIB)),
        (FileSystem::Fat32, 15 * GIB, Some(8 * KIB)),
        (FileSystem::Fat32, 64 * GIB, Some(32 * KIB)),
        (FileSystem::ExFat, 128 * MIB, Some(4 * KIB)),
        (FileSystem::ExFat, 30 * GIB, Some(32 * KIB)),
        (FileSystem::ExFat, 256 * GIB, Some(128 * KIB)),
        (FileSystem::Ntfs, TIB, Some(4 * KIB)),
        (FileSystem::Ext4, 64 * GIB, None),
    ];
    for (filesystem, size, expected) in cases {
        let expected = expected.map(|bytes| u32::try_from(bytes).unwrap());
        assert_eq!(
            filesystem.default_cluster(size, SECTOR),
            expected,
            "{filesystem:?} on {size} bytes"
        );
    }
}

#[test]
fn fat32_refuses_clusters_that_leave_too_few() {
    let clusters = FileSystem::Fat32.clusters(GIB, SECTOR);
    assert!(clusters.contains(&4096));
    assert!(!clusters.contains(&65536));
    assert!(!FileSystem::Fat32.fits(16 * MIB, SECTOR));
}

#[test]
fn clusters_never_go_below_sector() {
    let clusters = FileSystem::ExFat.clusters(64 * GIB, 4096);
    assert_eq!(clusters.first(), Some(&4096));
    assert_eq!(FileSystem::Ext4.clusters(GIB, 4096), vec![4096]);
}

#[test]
fn labels_follow_filesystem_rules() {
    assert_eq!(
        FileSystem::Fat32.normalize_label("usb stick"),
        Ok("USB STICK".to_owned())
    );
    assert_eq!(
        FileSystem::Fat32.normalize_label("a.b"),
        Err(LabelError::Forbidden('.'))
    );
    assert_eq!(
        FileSystem::Fat32.normalize_label("写真"),
        Err(LabelError::Forbidden('写'))
    );
    assert_eq!(
        FileSystem::ExFat.normalize_label("写真とビデオの保存用ドライブ"),
        Err(LabelError::TooLong { limit: 11 })
    );
    assert_eq!(
        FileSystem::Ntfs.normalize_label("写真とビデオ"),
        Ok("写真とビデオ".to_owned())
    );
    assert_eq!(
        FileSystem::Ext4.normalize_label("seventeen-bytes!!"),
        Err(LabelError::TooLong { limit: 16 })
    );
}

#[test]
fn fitted_labels_are_valid() {
    let fitted = FileSystem::Fat32.fit_label("CCCOMA_X64FRE_EN-US_DV9");
    assert_eq!(fitted, "CCCOMA_X64F");
    assert_eq!(FileSystem::Fat32.normalize_label(&fitted), Ok(fitted));
}

#[test]
fn mkfs_arguments_name_clusters() {
    assert_eq!(
        FileSystem::Fat32.mkfs_args(Some(32768), SECTOR),
        ["-F", "32", "-s", "64"]
    );
    assert_eq!(FileSystem::Fat32.mkfs_args(None, SECTOR), ["-F", "32"]);
    assert_eq!(
        FileSystem::ExFat.mkfs_args(Some(131_072), SECTOR),
        ["-c", "131072"]
    );
    assert_eq!(
        FileSystem::Xfs.mkfs_args(Some(4096), SECTOR),
        ["-b", "size=4096"]
    );
    assert!(FileSystem::Btrfs.mkfs_args(Some(4096), SECTOR).is_empty());
}

#[test]
fn partition_types_match_schemes() {
    assert_eq!(FileSystem::Fat32.partition_type(Scheme::Mbr), "0x0c");
    assert_eq!(FileSystem::Ntfs.partition_type(Scheme::Mbr), "0x07");
    assert_eq!(FileSystem::Ext4.partition_type(Scheme::Mbr), "0x83");
    assert_eq!(
        FileSystem::ExFat.partition_type(Scheme::Gpt),
        "ebd0a0a2-b9e5-4433-87c0-68b6b72699c7"
    );
}

#[test]
fn mbr_stops_at_two_terabytes_of_small_sectors() {
    assert!(Scheme::Mbr.fits(2 * TIB, SECTOR));
    assert!(!Scheme::Mbr.fits(3 * TIB, SECTOR));
    assert!(Scheme::Mbr.fits(3 * TIB, 4096));
    assert_eq!(Scheme::suggested(64 * GIB, SECTOR), Scheme::Mbr);
    assert_eq!(Scheme::suggested(4 * TIB, SECTOR), Scheme::Gpt);
}
