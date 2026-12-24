use std::os::unix::fs::PermissionsExt as _;

use rikka_proton_cache::{Cache, Table};
use rikka_proton_pgp::SymmetricKey;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
struct Note {
    title: String,
    pages: u32,
}

const NOTES: Table<Note> = Table::new("notes");
fn note(title: &str, pages: u32) -> Note {
    Note {
        title: title.to_owned(),
        pages,
    }
}

#[test]
fn records_persist_sealed_and_private() {
    let dir = tempfile::tempdir().unwrap();
    let key = SymmetricKey::generate();
    {
        let cache = Cache::open(dir.path().join("account"), key.clone()).unwrap();
        cache.put(&NOTES, "kept", note("a secret title", 7));
        cache.flush().unwrap();
    }

    let file = dir.path().join("account").join("cache.sqlite");
    let mode = std::fs::metadata(&file).unwrap().permissions().mode();
    assert_eq!(mode & 0o777, 0o600);
    let folder = std::fs::metadata(dir.path().join("account"))
        .unwrap()
        .permissions()
        .mode();
    assert_eq!(folder & 0o777, 0o700);

    let raw = std::fs::read(&file).unwrap();
    let wal = std::fs::read(file.with_extension("sqlite-wal")).unwrap_or_default();
    for bytes in [&raw, &wal] {
        assert!(
            !bytes.windows(14).any(|window| window == b"a secret title"),
            "plaintext found on disk"
        );
        assert!(!bytes.windows(4).any(|window| window == b"kept"));
    }

    let reopened = Cache::open(dir.path().join("account"), key).unwrap();
    assert_eq!(
        reopened.get(&NOTES, "kept"),
        Some(note("a secret title", 7))
    );

    let stranger = Cache::open(dir.path().join("account"), SymmetricKey::generate()).unwrap();
    assert_eq!(stranger.get(&NOTES, "kept"), None);
    assert!(stranger.entries(&NOTES).is_empty());
}

#[test]
fn batch_is_atomic() {
    let cache = Cache::in_memory(SymmetricKey::generate()).unwrap();
    cache.put(&NOTES, "gone", note("gone", 0));
    let mut batch = cache.batch();
    batch
        .put(&NOTES, "one", note("one", 1))
        .put(&NOTES, "two", note("two", 2))
        .remove(&NOTES, "gone");
    assert_eq!(cache.get(&NOTES, "one"), None);
    batch.commit();
    cache.flush().unwrap();

    assert_eq!(cache.values(&NOTES), vec![note("one", 1), note("two", 2)]);
}

#[test]
fn failed_batch_lands_once_the_store_recovers() {
    let dir = tempfile::tempdir().unwrap();
    let key = SymmetricKey::generate();
    let cache = Cache::open(dir.path(), key.clone()).unwrap();
    cache.put(&NOTES, "a", note("first", 1));
    cache.flush().unwrap();

    let outside = rusqlite::Connection::open(cache.path().unwrap()).unwrap();
    outside
        .execute_batch("ALTER TABLE records RENAME TO parked")
        .unwrap();
    cache.replace(&NOTES, [("b".to_owned(), note("second", 2))]);
    assert!(cache.flush().is_err());
    assert_eq!(cache.values(&NOTES), [note("second", 2)]);

    outside
        .execute_batch("ALTER TABLE parked RENAME TO records")
        .unwrap();
    cache.flush().unwrap();

    let reopened = Cache::open(dir.path(), key).unwrap();
    assert_eq!(reopened.values(&NOTES), [note("second", 2)]);
}

#[test]
fn cache_of_another_shape_is_rebuilt() {
    let dir = tempfile::tempdir().unwrap();
    let key = SymmetricKey::generate();
    {
        let older = rusqlite::Connection::open(dir.path().join("cache.sqlite")).unwrap();
        older
            .execute_batch(
                "CREATE TABLE records (
                    tbl TEXT NOT NULL,
                    key BLOB NOT NULL,
                    sealed BLOB NOT NULL,
                    PRIMARY KEY (tbl, key)
                ) WITHOUT ROWID;
                INSERT INTO records VALUES ('notes', x'00', x'00');
                PRAGMA user_version = 1;",
            )
            .unwrap();
    }

    let cache = Cache::open(dir.path(), key.clone()).unwrap();
    cache.put(&NOTES, "fresh", note("rebuilt", 1));
    cache.flush().unwrap();
    assert_eq!(cache.entries(&NOTES).len(), 1);
    drop(cache);

    let reopened = Cache::open(dir.path(), key).unwrap();
    assert_eq!(reopened.get(&NOTES, "fresh"), Some(note("rebuilt", 1)));
}

#[test]
fn a_corrupt_cache_starts_empty() {
    let dir = tempfile::tempdir().unwrap();
    let key = SymmetricKey::generate();
    std::fs::write(
        dir.path().join("cache.sqlite"),
        "no database at all".repeat(400),
    )
    .unwrap();

    let cache = Cache::open(dir.path(), key).unwrap();
    assert_eq!(cache.get(&NOTES, "kept"), None);
    cache.put(&NOTES, "kept", note("again", 1));
    cache.flush().unwrap();
}
