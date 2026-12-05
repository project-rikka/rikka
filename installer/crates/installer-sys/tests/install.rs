use installer_core::{
    Answers, BINARY_CACHE, DiskKind, Extent, Filesystem, Method, PartitionType, Storage, Table,
};
use installer_sys::{DemoHost, Environment, Event, disks};

use crate::support::{FailingHost, answers, encrypted, finished, position, run};

#[test]
fn install_writes_disk_in_order() {
    let host = DemoHost::default();
    let (journal, events) = run(&host, &answers());
    assert!(finished(&events), "{events:?}");

    let sgdisk: Vec<&String> = journal
        .iter()
        .filter(|entry| entry.starts_with("sgdisk"))
        .collect();
    assert_eq!(sgdisk.len(), 2, "{journal:#?}");
    assert_eq!(sgdisk[0], "sgdisk --zap-all /dev/nvme0n1");
    let table = sgdisk[1];
    assert!(
        table.starts_with(
            "sgdisk --clear --new=1:2048:2099199 --typecode=1:ef00 --change-name=1:RIKKA-ESP \
             --new=2:2099200:"
        ),
        "{table}"
    );
    assert!(table.ends_with("--typecode=2:8304 --change-name=2:RIKKA-ROOT /dev/nvme0n1"));

    let made = journal
        .iter()
        .rposition(|entry| entry.starts_with("mkfs."))
        .expect("journal should contain mkfs");
    let settle_index = made
        + journal[made..]
            .iter()
            .position(|entry| entry == "udevadm settle --timeout=30")
            .expect("journal should settle after mkfs");
    let subvolume = position(&journal, "btrfs subvolume create /mnt/home");
    let home = position(
        &journal,
        "mount -t btrfs -o compress=zstd:1,noatime,subvol=home /dev/nvme0n1p2 /mnt/home",
    );
    let first_mount = journal
        .iter()
        .position(|entry| entry.starts_with("mount "))
        .expect("journal should contain a mount");
    assert!(
        settle_index < first_mount && subvolume < home,
        "{journal:#?}"
    );
    for entry in journal.iter().filter(|entry| entry.starts_with("mount ")) {
        assert!(entry.starts_with("mount -t "), "{entry}");
    }

    let locked = position(
        &journal,
        "nix --extra-experimental-features 'nix-command flakes' flake lock /mnt/etc/nixos",
    );
    let installed = position(
        &journal,
        &format!(
            "nixos-install --root /mnt --flake /mnt/etc/nixos#workstation --no-root-passwd \
             --no-channel-copy --option extra-substituters {} --option extra-trusted-public-keys {}",
            BINARY_CACHE.substituter, BINARY_CACHE.public_key
        ),
    );
    assert!(locked < installed, "{journal:#?}");
    assert!(
        journal
            .iter()
            .any(|entry| entry.starts_with("mkdir /mnt/etc/nixos-secrets (700)"))
    );
    assert!(
        journal
            .iter()
            .any(|entry| entry.starts_with("write /mnt/etc/nixos-secrets/eldodebug (400,"))
    );
}

#[test]
fn encryption_formats_mapping_not_partition() {
    let host = DemoHost::default();
    let (journal, events) = run(&host, &encrypted());
    assert!(finished(&events));

    position(
        &journal,
        "cryptsetup luksFormat --type luks2 --pbkdf argon2id --batch-mode --key-file - /dev/nvme0n1p2",
    );
    position(
        &journal,
        "cryptsetup open --key-file - --persistent --allow-discards /dev/nvme0n1p2 cryptroot",
    );
    position(
        &journal,
        "mkfs.btrfs --force --label nixos /dev/mapper/cryptroot",
    );
    assert!(
        !journal
            .iter()
            .any(|entry| entry.starts_with("mkfs.") && entry.contains("nvme0n1p2")),
        "the container itself is never formatted"
    );
    assert!(!journal.iter().any(|entry| entry.contains("passphrase")));
}

#[test]
fn failure_releases_acquired_resources() {
    let mut ext4 = answers();
    ext4.storage.filesystem = Filesystem::Ext4;
    for (program, answers, given_back) in [
        (
            "nixos-install",
            encrypted(),
            &["umount --recursive /mnt", "cryptsetup close cryptroot"][..],
        ),
        ("sgdisk", answers(), &[][..]),
        ("mount", ext4, &[][..]),
    ] {
        let host = FailingHost::new(program);
        let (journal, events) = run(&host, &answers);
        assert!(
            events
                .iter()
                .any(|event| matches!(event, Event::Failed(message) if message.contains("rigged"))),
            "{program}: {events:?}"
        );
        let failed = journal
            .iter()
            .position(|entry| entry.starts_with(program))
            .expect("rigged program should have run");
        let unwound: Vec<&str> = journal[failed..]
            .iter()
            .filter(|entry| {
                ["umount", "swapoff", "cryptsetup close"]
                    .iter()
                    .any(|undo| entry.starts_with(undo))
            })
            .map(String::as_str)
            .collect();
        assert_eq!(unwound, given_back, "{program}: {journal:#?}");
    }
}

#[test]
fn installs_beside_windows_without_touching_it() {
    let mut storage = Storage::new(disks(&DemoHost::default()).expect("demo disks"));
    storage.method = Method::Manual;
    let free = *storage.manual.disks()[0]
        .free()
        .last()
        .expect("windows leaves free space");
    storage
        .manual
        .install_into(0, free, Filesystem::Btrfs, false)
        .expect("Rikka fits beside windows");
    let answers = Answers {
        storage,
        ..answers()
    };

    let (journal, events) = run(&DemoHost::default(), &answers);
    assert!(finished(&events), "{events:?}");

    let sgdisk: Vec<&String> = journal
        .iter()
        .filter(|entry| entry.starts_with("sgdisk"))
        .collect();
    assert_eq!(sgdisk.len(), 1, "{journal:#?}");
    for part in [
        "--new=5:",
        "--typecode=5:ea00",
        "--new=6:",
        "--typecode=6:8304",
    ] {
        assert!(sgdisk[0].contains(part), "{part}: {}", sgdisk[0]);
    }
    assert!(!sgdisk[0].contains("--clear") && !sgdisk[0].contains("--delete"));

    let windows = ["nvme0n1p1", "nvme0n1p2", "nvme0n1p3", "nvme0n1p4"];
    for entry in &journal {
        let writes = ["wipefs", "mkfs", "mkswap", "cryptsetup", "sgdisk --zap-all"]
            .iter()
            .any(|program| entry.starts_with(program));
        assert!(
            !(writes && windows.iter().any(|node| entry.contains(node))),
            "{entry}"
        );
        assert_ne!(entry, "wipefs --all --force /dev/nvme0n1");
    }

    position(&journal, "mkfs.fat -F 32 -n BOOT /dev/nvme0n1p5");
    let root = position(
        &journal,
        "mount -t btrfs -o compress=zstd:1,noatime,subvol=root /dev/nvme0n1p6 /mnt",
    );
    let esp = position(
        &journal,
        "mount -t vfat -o fmask=0077,dmask=0077 /dev/nvme0n1p1 /mnt/efi",
    );
    let boot = position(
        &journal,
        "mount -t vfat -o fmask=0077,dmask=0077 /dev/nvme0n1p5 /mnt/boot",
    );
    assert!(root < esp && root < boot, "{journal:#?}");
}

#[test]
fn reads_partition_tables() {
    let found = disks(&DemoHost::default()).expect("demo host should answer lsblk and sfdisk");
    let names: Vec<&str> = found.iter().map(|disk| disk.name.as_str()).collect();
    assert_eq!(names, ["nvme0n1", "sda", "sdb"]);

    let nvme = &found[0];
    assert_eq!(nvme.kind, DiskKind::Nvme);
    assert!(!nvme.in_use);
    assert_eq!(
        nvme.table,
        Table::Gpt {
            usable: Extent::between(34 * 512, 1_000_215_183 * 512)
        }
    );
    let kinds: Vec<(u32, PartitionType)> = nvme
        .partitions
        .iter()
        .map(|partition| (partition.number, partition.kind.clone()))
        .collect();
    assert_eq!(
        kinds,
        [
            (1, PartitionType::Esp),
            (2, PartitionType::MicrosoftReserved),
            (3, PartitionType::MicrosoftData),
            (4, PartitionType::WindowsRecovery),
        ]
    );
    assert_eq!(nvme.partitions[0].filesystem.as_deref(), Some("vfat"));
    assert_eq!(
        nvme.partitions[2].extent,
        Extent::new(239_616 * 512, 629_145_600 * 512)
    );

    assert_eq!(found[1].table, Table::Blank);
    assert!(found[2].in_use);
    assert_eq!(
        found[2].table,
        Table::Foreign {
            label: "dos".to_owned()
        }
    );
}

#[test]
fn reads_rikka_catalog() {
    let environment = Environment::probe(&DemoHost::default());
    let catalog = environment
        .catalog
        .as_ref()
        .expect("demo host should answer nix eval");
    assert!(catalog.find("base").is_some());
    assert!(
        !environment
            .blockers()
            .iter()
            .any(|blocker| blocker.message.contains("catalog"))
    );
}
