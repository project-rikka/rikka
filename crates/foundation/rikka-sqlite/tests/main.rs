use rusqlite::Connection;

#[test]
fn a_damaged_database_is_told_and_leaves_with_its_logs() {
    let folder = tempfile::tempdir().unwrap();
    let path = folder.path().join("store.sqlite");
    let damage = || {
        std::fs::write(&path, "no database, but long enough to be read as one").unwrap();
        std::fs::write(folder.path().join("store.sqlite-wal"), "log").unwrap();
    };
    let files = || std::fs::read_dir(folder.path()).unwrap().count();

    damage();
    let error = Connection::open(&path)
        .and_then(|connection| connection.execute_batch("CREATE TABLE kept (id)"))
        .unwrap_err();
    assert!(rikka_sqlite::is_corrupt(&error), "{error}");

    damage();
    rikka_sqlite::remove(&path).unwrap();
    assert_eq!(files(), 0);
    rikka_sqlite::remove(&path).unwrap();

    damage();
    let kept = rikka_sqlite::set_aside(&path).unwrap().unwrap();
    assert!(kept.exists() && !path.exists());
    assert_eq!(files(), 2);
}
