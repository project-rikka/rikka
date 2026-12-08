use installer_core::{
    Answers, ByteSize, Catalog, Disk, DiskKind, Extent, Filesystem, GeneratedFile, Gpu, GpuVendor,
    Keyboard, Locale, Partition, PartitionType, Secret, Storage, Table, generate,
};

pub(crate) const CATALOG: &str = r#"{"components": {
  "base": {"name": "Rikka desktop", "summary": "The session", "offer": "required", "version": "0.1.0", "installed": true},
  "browser": {"name": "Browser", "summary": "Browse the web", "offer": "selected", "version": "0.1.0", "installed": false},
  "cut": {"name": "Cut", "summary": "Edit video", "offer": "offered", "version": "0.2.0", "installed": false},
  "files": {"name": "Files", "summary": "Browse files", "offer": "required", "version": "0.1.0", "installed": true},
  "paint": {"name": "Paint", "summary": "Edit pictures", "offer": "selected", "version": "0.1.0", "installed": false}
}}"#;

pub(crate) fn catalog() -> Catalog {
    Catalog::parse(CATALOG).expect("the fixture parses")
}

pub(crate) const SECTOR: u64 = 512;

pub(crate) fn disk(size: ByteSize, path: &str) -> Disk {
    Disk {
        name: path.rsplit('/').next().unwrap_or_default().to_owned(),
        path: path.to_owned(),
        size,
        model: "Samsung SSD 980 PRO".to_owned(),
        kind: DiskKind::Nvme,
        removable: false,
        read_only: false,
        in_use: false,
        sector_size: SECTOR,
        table: Table::Blank,
        partitions: Vec::new(),
    }
}

fn partition(
    disk: &Disk,
    number: u32,
    start_mib: u64,
    size_mib: u64,
    kind: PartitionType,
    filesystem: Option<&str>,
) -> Partition {
    Partition {
        number,
        node: disk.partition_node(number),
        extent: Extent::new(start_mib * ByteSize::MIB, size_mib * ByteSize::MIB),
        kind,
        filesystem: filesystem.map(str::to_owned),
        label: String::new(),
    }
}

pub(crate) fn windows(esp_mib: u64) -> Disk {
    let mut disk = disk(ByteSize::from_gib(476), "/dev/nvme0n1");
    disk.table = Table::Gpt {
        usable: Extent::between(34 * SECTOR, disk.size.bytes() - 33 * SECTOR),
    };
    let ntfs = 1 + esp_mib + 16;
    disk.partitions = vec![
        partition(&disk, 1, 1, esp_mib, PartitionType::Esp, Some("vfat")),
        partition(
            &disk,
            2,
            1 + esp_mib,
            16,
            PartitionType::MicrosoftReserved,
            None,
        ),
        partition(
            &disk,
            3,
            ntfs,
            300 * 1024,
            PartitionType::MicrosoftData,
            Some("ntfs"),
        ),
        partition(
            &disk,
            4,
            ntfs + 300 * 1024,
            760,
            PartitionType::WindowsRecovery,
            Some("ntfs"),
        ),
    ];
    disk
}

pub(crate) fn erase(filesystem: Filesystem, encrypt: bool, zram: bool) -> Storage {
    let mut storage = Storage::new(vec![disk(ByteSize::from_gib(476), "/dev/nvme0n1")]);
    storage.filesystem = filesystem;
    storage.encrypt = encrypt;
    storage.zram = zram;
    storage.passphrase = Secret::from("a long passphrase");
    storage.passphrase_confirm = Secret::from("a long passphrase");
    storage
}

pub(crate) fn answers() -> Answers {
    let mut answers = Answers {
        locale: Locale::find("ja_JP.UTF-8").expect("entry should be in the catalog"),
        keyboard: Keyboard::find("Japanese (JIS 106)").expect("entry should be in the catalog"),
        addons: vec!["fcitx5-mozc".to_owned()],
        timezone: "Asia/Tokyo".to_owned(),
        online: true,
        hostname: "rikka".to_owned(),
        username: "eldodebug".to_owned(),
        password: Secret::from("correct horse battery"),
        storage: erase(Filesystem::Btrfs, false, true),
        ..Answers::default()
    };
    answers.offer(catalog());
    answers
}

pub(crate) fn gpu(vendor: GpuVendor, device: u16, kernel_module: &str) -> Gpu {
    Gpu {
        vendor,
        device,
        model: format!("{vendor:?} {device:#06x}"),
        kernel_module: kernel_module.to_owned(),
    }
}

pub(crate) fn generated(answers: &Answers) -> Vec<GeneratedFile> {
    generate(answers).expect("disk should fit the layout")
}

pub(crate) fn file<'a>(files: &'a [GeneratedFile], name: &str) -> &'a str {
    &files
        .iter()
        .find(|file| file.path.ends_with(&format!("/{name}")))
        .unwrap_or_else(|| panic!("{name} is generated"))
        .contents
}
