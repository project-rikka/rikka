use installer_core::{
    ALIGNMENT, Amount, BOOT_MOUNT, ByteSize, Change, Content, EFI_MOUNT, Extent, Filesystem, Flaw,
    Format, Layout, LayoutError, Method, PartitionType, Storage, Table,
};

use crate::support::{disk, windows};

fn beside_windows(esp_mib: u64) -> Layout {
    let mut layout = Layout::new(vec![windows(esp_mib)]);
    let free = *layout.disks()[0]
        .free()
        .last()
        .expect("windows leaves free space");
    layout
        .install_into(0, free, Filesystem::Btrfs, false)
        .expect("the free space fits Rikka");
    layout
}

fn kinds(layout: &Layout) -> Vec<(String, PartitionType)> {
    layout.disks()[0]
        .partitions()
        .iter()
        .map(|partition| (partition.node.clone(), layout.kind(partition)))
        .collect()
}

#[test]
fn erase_lays_out_esp_and_root() {
    for (path, filesystem, encrypt, root, device) in [
        (
            "/dev/nvme0n1",
            Filesystem::Btrfs,
            false,
            "/dev/nvme0n1p2",
            "/dev/nvme0n1p2",
        ),
        (
            "/dev/sda",
            Filesystem::Ext4,
            false,
            "/dev/sda2",
            "/dev/sda2",
        ),
        (
            "/dev/mmcblk0",
            Filesystem::Btrfs,
            true,
            "/dev/mmcblk0p2",
            "/dev/mapper/cryptroot",
        ),
    ] {
        let layout = Layout::erase(&disk(ByteSize::from_gib(256), path), filesystem, encrypt)
            .expect("the disk fits");
        assert!(
            layout.problems().is_empty(),
            "{path}: {:?}",
            layout.problems()
        );
        let plan = &layout.disks()[0];
        assert!(plan.is_wiped());
        let [esp, rest] = plan.partitions() else {
            panic!("{path}: two partitions");
        };
        assert_eq!(layout.kind(esp), PartitionType::Esp);
        assert!(esp.is_mounted_at(BOOT_MOUNT));
        assert_eq!(esp.extent.start % ALIGNMENT, 0);
        assert_eq!(rest.node, root);
        assert_eq!(layout.device(rest), device);
        let expected = match encrypt {
            true => PartitionType::Luks,
            false => PartitionType::LinuxRoot,
        };
        assert_eq!(layout.kind(rest), expected, "{path}");
        assert!(!layout.splits_boot());

        let mounts = layout.mounts();
        assert_eq!(mounts[0].point, "/", "{path}");
        assert!(mounts.iter().any(|mount| mount.point == BOOT_MOUNT));
    }
}

#[test]
fn erase_rejects_a_disk_too_small() {
    assert!(matches!(
        Layout::erase(
            &disk(ByteSize::from_gib(8), "/dev/sdb"),
            Filesystem::Ext4,
            false
        ),
        Err(LayoutError::TooSmall { .. })
    ));
}

#[test]
fn installs_beside_windows_without_touching_it() {
    for (esp_mib, splits, created) in [
        (100, true, &["/dev/nvme0n1p5", "/dev/nvme0n1p6"][..]),
        (1024, false, &["/dev/nvme0n1p5"][..]),
    ] {
        let layout = beside_windows(esp_mib);
        assert!(
            layout.problems().is_empty(),
            "{esp_mib}: {:?}",
            layout.problems()
        );
        assert_eq!(layout.splits_boot(), splits, "{esp_mib}");

        let plan = &layout.disks()[0];
        assert!(!plan.is_wiped());
        assert!(plan.deleted().is_empty());
        assert!(layout.retyped(plan).is_empty());
        let made: Vec<&str> = plan.created().iter().map(|p| p.node.as_str()).collect();
        assert_eq!(made, created, "{esp_mib}");
        assert!(
            !layout.changes().iter().any(Change::destroys),
            "{esp_mib}: {:#?}",
            layout.changes()
        );

        let esp = plan.partition(1).expect("the ESP stays");
        let at = if splits { EFI_MOUNT } else { BOOT_MOUNT };
        assert_eq!(
            esp.content,
            Content::Keep {
                mount: Some(at.to_owned())
            }
        );
        if splits {
            assert!(
                kinds(&layout).contains(&("/dev/nvme0n1p5".to_owned(), PartitionType::Xbootldr))
            );
        }
    }
}

#[test]
fn alongside_takes_the_largest_free_space() {
    let mut storage = Storage::new(vec![disk(ByteSize::from_gib(64), "/dev/sda"), windows(260)]);
    storage.method = Method::Alongside;
    storage.target = Some("/dev/nvme0n1".to_owned());
    let layout = storage.layout().expect("windows leaves room");
    assert_eq!(layout.disks()[1], beside_windows(260).disks()[0]);
    assert!(!layout.disks()[0].is_changed());

    storage.target = Some("/dev/sda".to_owned());
    let blank = storage.layout().expect("a blank disk is all free space");
    assert!(!blank.changes().iter().any(Change::destroys));
    assert!(blank.problems().is_empty(), "{:?}", blank.problems());

    let mut full = windows(260);
    if let Table::Gpt { usable } = &mut full.table {
        usable.size = full
            .partitions
            .last()
            .expect("windows has partitions")
            .extent
            .end()
            - usable.start;
    }
    let mut crowded = Storage::new(vec![full]);
    crowded.method = Method::Alongside;
    assert!(matches!(crowded.layout(), Err(LayoutError::NoRoom { .. })));
}

type Edit = fn(&mut Layout);

#[test]
fn flags_layouts_that_cannot_boot() {
    let base = || beside_windows(100);
    let cases: [(&str, Edit, Flaw); 10] = [
        (
            "FAT root",
            |layout| {
                layout
                    .change(
                        0,
                        6,
                        Content::Format(Format::new(Filesystem::Fat32).mounted("/")),
                    )
                    .expect("editable");
            },
            Flaw::NotSystemFilesystem {
                point: "/".to_owned(),
                fstype: "vfat".to_owned(),
            },
        ),
        (
            "root unmounted",
            |layout| {
                layout
                    .change(0, 6, Content::Format(Format::new(Filesystem::Ext4)))
                    .expect("editable");
            },
            Flaw::NoRoot,
        ),
        (
            "no ESP",
            |layout| {
                layout
                    .change(0, 1, Content::Keep { mount: None })
                    .expect("editable");
                layout.delete(0, 5).expect("editable");
            },
            Flaw::NoEsp,
        ),
        (
            "small ESP as /boot",
            |layout| {
                layout.delete(0, 5).expect("editable");
                layout
                    .change(
                        0,
                        1,
                        Content::Keep {
                            mount: Some(BOOT_MOUNT.to_owned()),
                        },
                    )
                    .expect("editable");
            },
            Flaw::BootTooSmall {
                size: ByteSize::from_mib(100),
                split: false,
            },
        ),
        (
            "/efi without /boot",
            |layout| {
                layout.delete(0, 5).expect("editable");
            },
            Flaw::EfiWithoutBoot,
        ),
        (
            "Windows mounted",
            |layout| {
                layout
                    .change(
                        0,
                        3,
                        Content::Keep {
                            mount: Some("/home".to_owned()),
                        },
                    )
                    .expect("editable");
            },
            Flaw::CannotMount {
                node: "/dev/nvme0n1p3".to_owned(),
                fstype: "ntfs".to_owned(),
            },
        ),
        (
            "mounted twice",
            |layout| {
                layout
                    .change(
                        0,
                        5,
                        Content::Format(Format::new(Filesystem::Fat32).mounted("/nix")),
                    )
                    .expect("editable");
            },
            Flaw::DuplicateMount("/nix".to_owned()),
        ),
        (
            "reserved mount",
            |layout| {
                layout
                    .change(
                        0,
                        3,
                        Content::Format(Format::new(Filesystem::Ext4).mounted("/proc")),
                    )
                    .expect("editable");
            },
            Flaw::BadMount("/proc".to_owned()),
        ),
        (
            "relative mount",
            |layout| {
                layout
                    .change(
                        0,
                        3,
                        Content::Format(Format::new(Filesystem::Ext4).mounted("data")),
                    )
                    .expect("editable");
            },
            Flaw::BadMount("data".to_owned()),
        ),
        (
            "encrypted /boot",
            |layout| {
                layout
                    .change(
                        0,
                        5,
                        Content::Format(
                            Format::new(Filesystem::Fat32)
                                .mounted(BOOT_MOUNT)
                                .encrypted(true),
                        ),
                    )
                    .expect("editable");
            },
            Flaw::BootEncrypted(BOOT_MOUNT.to_owned()),
        ),
    ];
    for (name, edit, flaw) in cases {
        let mut layout = base();
        edit(&mut layout);
        assert!(
            layout.problems().contains(&flaw),
            "{name}: {:?}",
            layout.problems()
        );
    }
}

#[test]
fn new_partitions_reuse_freed_numbers_on_aligned_bounds() {
    let mut layout = Layout::new(vec![windows(100)]);
    layout.delete(0, 3).expect("windows is deletable");
    let freed = layout.disks()[0].free()[0];
    assert_eq!(freed.start % ALIGNMENT, 0);

    let size = ByteSize::from_gib(20);
    let number = layout
        .create(
            0,
            freed,
            size,
            Format::new(Filesystem::Ext4).mounted("/data"),
        )
        .expect("the freed space fits");
    assert_eq!(number, 3);

    let plan = &layout.disks()[0];
    let made = plan.partition(3).expect("it is planned");
    assert_eq!(made.extent, Extent::new(freed.start, size.bytes()));
    assert!(made.is_new());
    assert_eq!(plan.deleted().len(), 1);
    assert!(layout.changes().iter().any(|change| matches!(
        change,
        Change::Delete(partition) if partition.node == "/dev/nvme0n1p3"
    )));
    assert!(matches!(
        layout.create(
            0,
            freed,
            ByteSize::from_gib(400),
            Format::new(Filesystem::Ext4)
        ),
        Err(LayoutError::NoRoom { .. })
    ));
}

#[test]
fn free_space_follows_disk_order_not_numbering() {
    let mut moved = windows(100);
    moved.partitions.swap(2, 3);
    let layout = Layout::new(vec![moved]);
    let plan = &layout.disks()[0];
    for gap in plan.free() {
        assert!(
            plan.partitions()
                .iter()
                .all(|partition| gap.end() <= partition.extent.start
                    || partition.extent.end() <= gap.start),
            "{gap:?} overlaps a partition"
        );
    }
    assert_eq!(plan.free().len(), 1);
}

#[test]
fn refuses_tables_and_disks_it_must_not_change() {
    let mut mbr = disk(ByteSize::from_gib(64), "/dev/sdb");
    mbr.table = Table::Foreign {
        label: "dos".to_owned(),
    };
    let mut layout = Layout::new(vec![mbr.clone()]);
    let anywhere = Extent::new(ByteSize::MIB, 0);
    assert!(matches!(
        layout.create(
            0,
            anywhere,
            ByteSize::from_gib(1),
            Format::new(Filesystem::Ext4)
        ),
        Err(LayoutError::NotGpt { .. })
    ));
    layout.wipe(0).expect("an idle disk can be wiped");
    let free = layout.disks()[0].free()[0];
    layout
        .create(
            0,
            free,
            ByteSize::from_gib(1),
            Format::new(Filesystem::Ext4),
        )
        .expect("a wiped disk takes partitions");

    let mut busy = mbr;
    busy.in_use = true;
    let mut layout = Layout::new(vec![busy]);
    assert!(matches!(layout.wipe(0), Err(LayoutError::Busy { .. })));
}

#[test]
fn parses_partition_sizes() {
    let free = ByteSize::from_gib(100);
    for (text, wanted) in [
        ("", Ok(free)),
        ("all", Ok(free)),
        ("50%", Ok(ByteSize::from_gib(50))),
        ("100%", Ok(free)),
        ("20G", Ok(ByteSize::from_gib(20))),
        ("512 MiB", Ok(ByteSize::from_mib(512))),
        ("1.5g", Ok(ByteSize::from_mib(1536))),
        ("200G", Err(())),
        ("20", Err(())),
        ("101%", Err(())),
        ("lots", Err(())),
    ] {
        let resolved = text
            .parse::<Amount>()
            .and_then(|amount| amount.resolve(free))
            .map_err(|_| ());
        assert_eq!(resolved, wanted, "{text:?}");
    }
}
