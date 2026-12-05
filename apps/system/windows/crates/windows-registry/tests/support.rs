use std::path::Path;

use jiff::Timestamp;
use windows_registry::{Hive, HiveFile};

const DATA: &str = "apps/system/windows/crates/windows-registry/tests/data";

pub(crate) const FIXTURE_SECONDS: i64 = 1_700_000_000;

pub(crate) fn fixture(name: &str) -> Vec<u8> {
    std::fs::read(Path::new(DATA).join(name)).expect("fixture is readable")
}

pub(crate) fn hive(name: &str) -> Hive {
    Hive::parse(&fixture(name)).expect("fixture parses")
}

pub(crate) fn edit_time() -> Timestamp {
    Timestamp::from_second(FIXTURE_SECONDS).expect("fixture time is valid")
}

pub(crate) fn prefix() -> tempfile::TempDir {
    let folder = tempfile::tempdir().expect("temporary folder");
    for file in HiveFile::ALL {
        std::fs::write(
            folder.path().join(file.file_name()),
            fixture(file.file_name()),
        )
        .expect("hive is written");
    }
    folder
}
