use std::ffi::OsString;
use std::os::unix::ffi::OsStringExt as _;
use std::path::PathBuf;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use rikka_file_admin_protocol::{EntryRecord, TimeRecord};
use rikka_file_operations::{Entry, EntryKind, Link};

#[test]
fn entries_survive_the_wire() {
    let unreadable_name = PathBuf::from(OsString::from_vec(b"/etc/caf\xe9".to_vec()));
    let entries = [
        Entry {
            path: PathBuf::from("/etc/hosts"),
            name: "hosts".to_owned(),
            kind: EntryKind::File,
            size: 412,
            modified: Some(UNIX_EPOCH + Duration::new(1_700_000_000, 123)),
            created: None,
            mode: 0o100_644,
            link: None,
        },
        Entry {
            path: PathBuf::from("/etc/localtime"),
            name: "localtime".to_owned(),
            kind: EntryKind::Special,
            size: 0,
            modified: Some(UNIX_EPOCH - Duration::new(3, 250_000_000)),
            created: Some(UNIX_EPOCH),
            mode: 0o120_777,
            link: Some(Link {
                target: PathBuf::from("/etc/zoneinfo/Asia/Tokyo"),
                broken: true,
            }),
        },
        Entry {
            path: unreadable_name.clone(),
            name: unreadable_name
                .file_name()
                .map(|name| name.to_string_lossy().into_owned())
                .unwrap_or_default(),
            kind: EntryKind::Directory,
            size: 0,
            modified: None,
            created: None,
            mode: 0o40_700,
            link: None,
        },
    ];
    for entry in entries {
        let carried = Entry::from(EntryRecord::from(&entry));
        assert_eq!(carried, entry);
    }
}

#[test]
fn malformed_times_are_unknown() {
    let far = UNIX_EPOCH + Duration::from_secs(u64::from(u32::MAX) * 4);
    let carried: Option<SystemTime> = TimeRecord::from(Some(far)).into();
    assert_eq!(carried, Some(far));
    let unknown: Option<SystemTime> = TimeRecord::from(None).into();
    assert_eq!(unknown, None);
}
