use std::fs;

use windows_library::Snapshot;

use crate::support::{Fixture, Link, Place};

const FOO: &str = "C:\\Program Files\\Foo\\foo.exe";
const BAR: &str = "C:\\Program Files\\Bar\\bar.exe";

#[test]
fn empty_prefix_has_no_shortcuts() {
    let fixture = Fixture::new();
    let snapshot = Snapshot::take(&fixture.prefix).unwrap();
    assert!(snapshot.is_empty());
    assert!(snapshot.detect(&fixture.prefix).candidates.is_empty());
}

#[test]
fn snapshot_covers_start_menus_and_desktops() {
    let fixture = Fixture::new();
    fixture.install(FOO);
    let link = Link::to(FOO);
    let places = [
        (Place::CommonStartMenu, "Foo/Foo.lnk"),
        (Place::UserStartMenu, "Foo.LNK"),
        (Place::PublicDesktop, "Foo.lnk"),
        (Place::UserDesktop, "Foo.lnk"),
    ];
    for (place, name) in places {
        fixture.shortcut(place, name, &link);
    }
    fixture.shortcut_bytes(Place::CommonStartMenu, "Foo/notes.txt", b"text");
    fixture.shortcut_bytes(
        Place::CommonStartMenu,
        "Foo/site.url",
        b"[InternetShortcut]",
    );
    let snapshot = Snapshot::take(&fixture.prefix).unwrap();
    assert_eq!(snapshot.len(), 4);
    assert_eq!(snapshot.paths().count(), 4);
}

#[test]
fn new_since_reports_new_and_changed_shortcuts() {
    let fixture = Fixture::new();
    fixture.install(FOO);
    fixture.install(BAR);
    let kept = fixture.shortcut(Place::CommonStartMenu, "Foo.lnk", &Link::to(FOO));
    let changed = fixture.shortcut(Place::CommonStartMenu, "Changed.lnk", &Link::to(FOO));
    let before = Snapshot::take(&fixture.prefix).unwrap();
    assert!(before.new_since(&before).is_empty());

    let added = fixture.shortcut(Place::UserDesktop, "Bar.lnk", &Link::to(BAR));
    fs::write(
        &changed,
        Link::to(FOO).arguments("-different arguments").build(),
    )
    .unwrap();
    let after = Snapshot::take(&fixture.prefix).unwrap();
    let news = after.new_since(&before);
    let mut found: Vec<_> = news.paths().map(ToOwned::to_owned).collect();
    found.sort();
    let mut expected = vec![added, changed];
    expected.sort();
    assert_eq!(found, expected);
    assert!(!news.paths().any(|path| path == kept));
    assert_eq!(after.new_since(&Snapshot::default()).len(), 3);
}

#[test]
fn candidates_come_from_new_shortcuts_only() {
    let fixture = Fixture::new();
    fixture.install(FOO);
    fixture.install(BAR);
    fixture.shortcut(Place::CommonStartMenu, "Foo.lnk", &Link::to(FOO));
    let before = Snapshot::take(&fixture.prefix).unwrap();
    fixture.shortcut(Place::CommonStartMenu, "Bar.lnk", &Link::to(BAR));
    let detection = Snapshot::take(&fixture.prefix)
        .unwrap()
        .new_since(&before)
        .detect(&fixture.prefix);
    let names: Vec<_> = detection
        .candidates
        .iter()
        .map(|candidate| candidate.name.as_str())
        .collect();
    assert_eq!(names, ["Bar"]);
    assert!(detection.skipped.is_empty());
}
