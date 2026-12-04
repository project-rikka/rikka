use std::fs::{self, File};

use rikka_fs::{is_same_file, replace};

#[test]
fn is_same_file_follows_the_name_not_the_handle() {
    let folder = tempfile::tempdir().unwrap();
    let path = folder.path().join("held.lock");
    fs::write(&path, "held").unwrap();
    let held = File::open(&path).unwrap();
    assert!(is_same_file(&held, &path).unwrap());

    replace(&path, "replaced").unwrap();
    assert!(!is_same_file(&held, &path).unwrap());

    fs::remove_file(&path).unwrap();
    assert!(!is_same_file(&held, &path).unwrap());
}
