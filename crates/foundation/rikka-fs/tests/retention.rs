use std::fs::File;
use std::path::Path;
use std::time::{Duration, SystemTime};

use rikka_fs::Retention;

const NAMES: [&str; 5] = ["1.log", "2.log", "3.log", "4.log", "notes.txt"];

fn kept(retention: Retention, spared: &str) -> Vec<&'static str> {
    let folder = tempfile::tempdir().unwrap();
    let start = SystemTime::now() - Duration::from_secs(60);
    for (age, name) in (0..).zip(NAMES) {
        let file = File::create(folder.path().join(name)).unwrap();
        file.set_len(10).unwrap();
        file.set_modified(start + Duration::from_secs(age)).unwrap();
    }
    let is_log = |path: &Path| path.extension().is_some_and(|end| end == "log");
    retention
        .enforce(folder.path(), is_log, |path| {
            path.file_name().is_some_and(|name| name == spared)
        })
        .unwrap();
    NAMES
        .into_iter()
        .filter(|name| folder.path().join(name).exists())
        .collect()
}

#[test]
fn oldest_files_past_either_limit_are_removed() {
    let by_count = Retention {
        files: 2,
        bytes: 1_000,
    };
    assert_eq!(kept(by_count, ""), ["3.log", "4.log", "notes.txt"]);
    assert_eq!(
        kept(by_count, "1.log"),
        ["1.log", "3.log", "4.log", "notes.txt"]
    );

    let by_size = Retention {
        files: 100,
        bytes: 30,
    };
    assert_eq!(kept(by_size, ""), ["2.log", "3.log", "4.log", "notes.txt"]);
}
