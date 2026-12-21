use std::collections::BTreeMap;

use launcher_instance::{ContentChanges, ContentRecord, Instances};

#[test]
fn damaged_config_is_reported_not_fatal() {
    let root = tempfile::tempdir().expect("temporary folder");
    let instances = Instances::new(root.path());
    instances.create("Good").expect("instance");
    std::fs::create_dir(root.path().join("broken")).expect("folder");
    std::fs::write(root.path().join("broken/instance.json"), "{").expect("config");
    let listing = instances.list().expect("instances list");
    assert_eq!(listing.instances.len(), 1);
    assert_eq!(listing.problems.len(), 1);
}

#[test]
fn content_changes_keep_records_stored_meanwhile() {
    let record = |sha512: &str| ContentRecord {
        sha512: sha512.to_owned(),
        ..ContentRecord::default()
    };
    let entries = |names: &[(&str, &str)]| -> BTreeMap<String, ContentRecord> {
        names
            .iter()
            .map(|(key, sha512)| ((*key).to_owned(), record(sha512)))
            .collect()
    };
    let before = entries(&[
        ("mods/a.jar", "a"),
        ("mods/b.jar", "b"),
        ("mods/c.jar", "c"),
    ]);
    let after = entries(&[
        ("mods/a.jar", "a"),
        ("mods/b.jar", "b2"),
        ("mods/d.jar", "d"),
    ]);
    let mut stored = entries(&[
        ("mods/a.jar", "a"),
        ("mods/c.jar", "c"),
        ("mods/e.jar", "e"),
    ]);
    ContentChanges::between(&before, &after).apply(&mut stored);
    assert_eq!(
        stored,
        entries(&[
            ("mods/a.jar", "a"),
            ("mods/b.jar", "b2"),
            ("mods/d.jar", "d"),
            ("mods/e.jar", "e")
        ])
    );
}
