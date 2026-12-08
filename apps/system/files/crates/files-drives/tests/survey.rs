use files_drives::{Content, DriveKind, Drives, Survey, Volume};
use rikka_test_bus::PrivateBus;
use rikka_test_objects::FakeService;
use zbus::zvariant::{ObjectPath, Value};

const SERVICE: &str = "org.freedesktop.UDisks2";
const ROOT: &str = "/org/freedesktop/UDisks2";
const BLOCK: &str = "org.freedesktop.UDisks2.Block";
const DRIVE: &str = "org.freedesktop.UDisks2.Drive";
const FILESYSTEM: &str = "org.freedesktop.UDisks2.Filesystem";
const PARTITION: &str = "org.freedesktop.UDisks2.Partition";
const PARTITION_TABLE: &str = "org.freedesktop.UDisks2.PartitionTable";
const LOOP: &str = "org.freedesktop.UDisks2.Loop";
const GIB: u64 = 1 << 30;
const EFI_SYSTEM: &str = "c12a7328-f81f-11d2-ba4b-00a0c93ec93b";

fn object(path: &str) -> Value<'static> {
    Value::from(ObjectPath::try_from(path.to_owned()).expect("a valid object path"))
}

fn bytes(text: &str) -> Value<'static> {
    let mut bytes = text.as_bytes().to_vec();
    bytes.push(0);
    Value::from(bytes)
}

fn path(name: &str) -> String {
    format!("{ROOT}/block_devices/{name}")
}

fn drive(service: &FakeService, name: &str, removable: bool) -> String {
    let at = format!("{ROOT}/drives/{name}");
    service.add(
        &at,
        DRIVE,
        [
            ("Vendor", Value::from("Vendor")),
            ("Model", Value::from(name.to_owned())),
            ("Removable", Value::from(removable)),
            ("MediaRemovable", Value::from(removable)),
            ("MediaAvailable", Value::from(true)),
            ("Ejectable", Value::from(false)),
            ("CanPowerOff", Value::from(removable)),
            (
                "ConnectionBus",
                Value::from(if removable { "usb" } else { "" }),
            ),
        ],
    );
    at
}

fn block(service: &FakeService, name: &str, drive: &str, usage: &str, kind: &str) -> String {
    let at = path(name);
    service.add(
        &at,
        BLOCK,
        [
            ("Device", bytes(&format!("/dev/{name}"))),
            ("Drive", object(drive)),
            ("Size", Value::from(32 * GIB)),
            ("IdUsage", Value::from(usage.to_owned())),
            ("IdType", Value::from(kind.to_owned())),
            ("IdLabel", Value::from("")),
            ("ReadOnly", Value::from(false)),
            ("HintIgnore", Value::from(false)),
        ],
    );
    at
}

fn table(service: &FakeService, disk: &str) {
    service.add(disk, PARTITION_TABLE, [("Type", Value::from("gpt"))]);
}

fn partition(service: &FakeService, at: &str, disk: &str, kind: &str) {
    service.add(
        at,
        PARTITION,
        [
            ("Table", object(disk)),
            ("Type", Value::from(kind.to_owned())),
            ("IsContainer", Value::from(false)),
            ("Size", Value::from(16 * GIB)),
        ],
    );
}

fn filesystem(service: &FakeService, at: &str, mounted: Option<&str>) {
    let points: Vec<Vec<u8>> = mounted
        .map(|point| {
            let mut point = point.as_bytes().to_vec();
            point.push(0);
            vec![point]
        })
        .unwrap_or_default();
    service.add(at, FILESYSTEM, [("MountPoints", Value::from(points))]);
}

fn surveyed(build: impl FnOnce(&FakeService)) -> Option<Survey> {
    let bus = PrivateBus::start()?;
    bus.stand_in_for_system_bus();
    let service = FakeService::serve(SERVICE, ROOT);
    build(&service);
    let drives = Drives::open(|| {});
    let survey = drives.survey();
    drop(bus);
    Some(survey)
}

fn volume<'a>(survey: &'a Survey, name: &str) -> &'a Volume {
    survey
        .volumes
        .iter()
        .find(|volume| volume.id.as_str() == path(name))
        .unwrap_or_else(|| panic!("{name} is surveyed"))
}

#[test]
fn system_disk_is_protected_while_removable_disk_is_offered() {
    let Some(survey) = surveyed(|service| {
        let usb = drive(service, "usb", true);
        let sdb = block(service, "sdb", &usb, "", "");
        table(service, &sdb);
        let sdb1 = block(service, "sdb1", &usb, "filesystem", "vfat");
        partition(service, &sdb1, &sdb, "0x0c");
        filesystem(service, &sdb1, Some("/run/media/user/STICK"));

        let nvme = drive(service, "nvme", false);
        let disk = block(service, "nvme0n1", &nvme, "", "");
        table(service, &disk);
        let efi = block(service, "nvme0n1p1", &nvme, "filesystem", "vfat");
        partition(service, &efi, &disk, EFI_SYSTEM);
        filesystem(service, &efi, Some("/boot"));
        let root = block(service, "nvme0n1p2", &nvme, "filesystem", "ext4");
        partition(
            service,
            &root,
            &disk,
            "0fc63daf-8483-4772-8e79-3d69d8477de4",
        );
        filesystem(service, &root, Some("/"));
        let data = block(service, "nvme0n1p3", &nvme, "filesystem", "ext4");
        partition(
            service,
            &data,
            &disk,
            "0fc63daf-8483-4772-8e79-3d69d8477de4",
        );
        filesystem(service, &data, None);
    }) else {
        return;
    };

    let stick = survey
        .disks
        .iter()
        .find(|disk| disk.id.as_str() == path("sdb"))
        .expect("the stick is a disk");
    assert_eq!(stick.kind, DriveKind::Removable);
    assert!(stick.is_writable());
    let system = survey
        .disks
        .iter()
        .find(|disk| disk.id.as_str() == path("nvme0n1"))
        .expect("the system disk is listed");
    assert!(system.holds_system);
    assert!(!system.is_writable());

    let partition = volume(&survey, "sdb1");
    assert!(partition.actions.format);
    assert!(partition.actions.whole_disk);
    assert_eq!(partition.disk.as_ref(), Some(&stick.id));

    let root = volume(&survey, "nvme0n1p2");
    assert!(!root.actions.format);
    assert!(!root.actions.whole_disk);

    let data = volume(&survey, "nvme0n1p3");
    assert!(data.actions.format);
    assert!(!data.actions.whole_disk);

    assert!(
        survey
            .volumes
            .iter()
            .all(|volume| volume.id.as_str() != path("nvme0n1p1"))
    );
}

#[test]
fn blank_stick_is_listed_as_unformatted() {
    let Some(survey) = surveyed(|service| {
        let usb = drive(service, "blank", true);
        block(service, "sdc", &usb, "", "");
    }) else {
        return;
    };
    let blank = volume(&survey, "sdc");
    assert_eq!(blank.content, Content::Unformatted);
    assert!(!blank.actions.format);
    assert!(blank.actions.whole_disk);
    assert!(!blank.actions.mount);
}

#[test]
fn own_disc_images_are_ejectable_images() {
    let Some(survey) = surveyed(|service| {
        let at = path("loop0");
        service.add(
            &at,
            BLOCK,
            [
                ("Device", bytes("/dev/loop0")),
                ("Drive", object("/")),
                ("Size", Value::from(GIB)),
                ("IdUsage", Value::from("filesystem")),
                ("IdType", Value::from("udf")),
                ("IdLabel", Value::from("CCCOMA_X64FRE_EN-US_DV9")),
                ("HintIgnore", Value::from(false)),
            ],
        );
        service.add(
            &at,
            LOOP,
            [
                ("BackingFile", bytes("/home/user/windows.iso")),
                (
                    "SetupByUID",
                    Value::from(u64::from(rustix::process::getuid().as_raw())),
                ),
            ],
        );
        filesystem(
            service,
            &at,
            Some("/run/media/user/CCCOMA_X64FRE_EN-US_DV9"),
        );
    }) else {
        return;
    };
    let image = volume(&survey, "loop0");
    assert_eq!(image.kind, DriveKind::Image);
    assert!(image.actions.eject);
    assert!(!image.actions.format);
    assert!(!image.actions.whole_disk);
}
