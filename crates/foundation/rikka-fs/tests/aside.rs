use rikka_fs::set_aside;

#[test]
fn an_unreadable_file_is_kept_with_its_companions() {
    let folder = tempfile::tempdir().unwrap();
    let file = folder.path().join("store.sqlite");
    assert_eq!(set_aside(&file, &["-wal"]).unwrap(), None);

    std::fs::write(&file, "broken").unwrap();
    std::fs::write(folder.path().join("store.sqlite-wal"), "log").unwrap();
    let kept = set_aside(&file, &["-wal", "-shm"]).unwrap().unwrap();

    assert_eq!(kept, folder.path().join("store.sqlite.unreadable"));
    assert_eq!(std::fs::read_to_string(&kept).unwrap(), "broken");
    let log = folder.path().join("store.sqlite.unreadable-wal");
    assert_eq!(std::fs::read_to_string(log).unwrap(), "log");
    assert!(!file.exists());
}

#[test]
fn an_earlier_unreadable_file_is_kept_too() {
    let folder = tempfile::tempdir().unwrap();
    let file = folder.path().join("store.sqlite");
    let kept = ["first", "second", "third"].map(|contents| {
        std::fs::write(&file, contents).unwrap();
        set_aside(&file, &["-wal"]).unwrap().unwrap()
    });
    let read = kept.map(|kept| std::fs::read_to_string(kept).unwrap());
    assert_eq!(read, ["first", "second", "third"]);
}

#[test]
fn a_log_left_behind_never_joins_another_store() {
    let folder = tempfile::tempdir().unwrap();
    let file = folder.path().join("store.sqlite");
    std::fs::write(folder.path().join("store.sqlite.unreadable-wal"), "old").unwrap();
    std::fs::write(&file, "broken").unwrap();

    let kept = set_aside(&file, &["-wal"]).unwrap().unwrap();
    assert_eq!(kept, folder.path().join("store.sqlite.unreadable-2"));
}
