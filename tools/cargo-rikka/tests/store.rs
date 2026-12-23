use std::os::unix::fs::PermissionsExt;

use std::time::Duration;

use cargo_rikka::{File, Limits, Realm, Store};

#[test]
fn stored_bytes_come_back_and_placed_copies_are_independent() {
    let folder = tempfile::tempdir().expect("a scratch folder is made");
    let store = Store::open(&folder.path().join("store"), Realm::Local).expect("the store opens");
    let digest = store.write(b"#!/bin/sh\n").expect("the bytes are stored");
    assert_eq!(store.read(&digest).as_deref(), Some(&b"#!/bin/sh\n"[..]));

    let file = File::plain(digest);
    let placed = folder.path().join("out/program");
    store.copy_out(&file, &placed).expect("the file is placed");
    std::fs::write(&placed, b"changed").expect("a placed file is writable");
    assert_eq!(store.read(&digest).as_deref(), Some(&b"#!/bin/sh\n"[..]));

    let mode = std::fs::metadata(&placed)
        .expect("the placed file exists")
        .permissions()
        .mode();
    assert_eq!(mode & 0o777, 0o644);
}

#[test]
fn a_sweep_spares_files_in_use() {
    let folder = tempfile::tempdir().expect("a scratch folder is made");
    let store = Store::open(folder.path(), Realm::Local).expect("the store opens");
    let digest = store.write(b"just made").expect("the bytes are stored");
    let swept = store
        .sweep(Limits {
            bytes: 0,
            unused: Duration::ZERO,
        })
        .expect("the store is swept");
    assert_eq!(swept.files, 0);
    assert!(store.has(&File::plain(digest)));
}
