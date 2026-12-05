use std::fs;
use std::os::unix::fs::symlink;

use windows_prefix::{Error, PrefixId};

use crate::support::store;

#[test]
fn creates_lists_renames_and_deletes() {
    let store = store();
    let first = store.prefixes.create("  Games ").expect("created");
    let second = store.prefixes.create("Office").expect("created");
    assert_ne!(first.prefix.id(), second.prefix.id());
    assert_eq!(first.metadata.name, "Games");
    assert_eq!(first.metadata.runner, None);
    assert!(first.prefix.home().is_dir());
    assert!(!first.prefix.is_initialized());
    assert_eq!(
        first.prefix.root(),
        store.prefixes.root().join(first.prefix.id().as_str())
    );

    first.prefix.rename("Steam Games").expect("renamed");
    first
        .prefix
        .set_runner("proton-10")
        .expect("runner recorded");
    let listing = store.prefixes.list().expect("listed");
    assert!(listing.unreadable.is_empty());
    let names: Vec<&str> = listing
        .prefixes
        .iter()
        .map(|entry| entry.metadata.name.as_str())
        .collect();
    assert_eq!(names, ["Steam Games", "Office"]);
    assert_eq!(
        listing.prefixes[0].metadata.runner.as_deref(),
        Some("proton-10")
    );
    assert_eq!(
        store.prefixes.get(second.prefix.id()).expect("found"),
        second.prefix
    );

    store.prefixes.delete(first.prefix.id()).expect("deleted");
    assert!(!first.prefix.root().exists());
    assert!(matches!(
        store.prefixes.get(first.prefix.id()),
        Err(Error::NotFound(_))
    ));
    assert!(matches!(first.prefix.rename(" "), Err(Error::EmptyName)));
}

#[test]
fn listing_reports_unreadable_metadata() {
    let store = store();
    let broken = store.prefixes.create("Broken").expect("created");
    fs::write(broken.prefix.metadata_path(), "{}").expect("metadata overwritten");
    fs::create_dir_all(store.prefixes.root().join("Not-An-Id")).expect("stray folder");
    let listing = store.prefixes.list().expect("listed");
    assert!(listing.prefixes.is_empty());
    assert_eq!(listing.unreadable.len(), 1);
    assert_eq!(listing.unreadable[0].prefix.id(), broken.prefix.id());
}

#[test]
fn missing_store_lists_nothing() {
    let store = store();
    let listing = store.prefixes.list().expect("listed");
    assert!(listing.prefixes.is_empty());
    assert!(!store.prefixes.root().exists());
}

#[test]
fn deletion_refuses_symlinked_and_busy_prefixes() {
    let store = store();
    let outside = store.folder.path().join("outside");
    fs::create_dir_all(&outside).expect("outside folder");
    fs::write(outside.join("keep"), b"data").expect("file");
    fs::create_dir_all(store.prefixes.root()).expect("store folder");
    symlink(&outside, store.prefixes.root().join("linked")).expect("link");
    let linked = PrefixId::new("linked").expect("valid id");
    assert!(matches!(
        store.prefixes.delete(&linked),
        Err(Error::SymlinkedPrefix { .. })
    ));
    assert!(outside.join("keep").exists());

    let busy = store.prefixes.create("Busy").expect("created");
    let _running = busy.prefix.lock_shared().expect("locked");
    assert!(matches!(
        store.prefixes.delete(busy.prefix.id()),
        Err(Error::Busy(_))
    ));
    assert!(busy.prefix.root().exists());
}

#[test]
fn prefix_ids_are_short_slugs() {
    for (id, valid) in [
        ("abc123", true),
        ("", false),
        ("ABC", false),
        ("../x", false),
        ("a-b", false),
        ("abcdefghijklmnopqrstuvwxyz0123456", false),
    ] {
        assert_eq!(PrefixId::new(id).is_ok(), valid, "{id}");
    }
    let store = store();
    let created = store.prefixes.create("Slug").expect("created");
    assert_eq!(created.prefix.id().as_str().len(), 8);
}

#[test]
fn containing_finds_the_prefix_holding_a_path() {
    let store = store();
    let created = store.prefixes.create("Games").expect("created");
    let inside = created.prefix.drive_c().join("Program Files/Game/game.exe");
    assert_eq!(store.prefixes.containing(&inside), Some(created.prefix));
    assert_eq!(
        store
            .prefixes
            .containing(&store.folder.path().join("elsewhere/game.exe")),
        None
    );
    assert_eq!(
        store
            .prefixes
            .containing(&store.prefixes.root().join("unknown1/pfx")),
        None
    );
}
