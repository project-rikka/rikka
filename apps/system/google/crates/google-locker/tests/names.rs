use google_locker::{Error, Keyfile, LockerKey, Placement};

use crate::support::{PASSPHRASE, key};

const AT: Placement<'static> = Placement {
    item: "item-1",
    parent: "parent-1",
};

#[test]
fn names_round_trip_and_hide_their_length_within_a_block() {
    for name in ["a", "決算報告 2026.xlsx", &"long name ".repeat(30)] {
        let sealed = key().seal_name(AT, name);

        assert_eq!(key().open_name(AT, &sealed).unwrap(), name);
        assert!(name.len() < 8 || !sealed.contains(name));
        assert_ne!(sealed, key().seal_name(AT, name));
    }
    assert_eq!(
        key().seal_name(AT, "a").len(),
        key().seal_name(AT, "abcdefghijklmnopqrstuvwxyz").len()
    );
}

#[test]
fn names_open_only_for_their_item_folder_and_key() {
    let sealed = key().seal_name(AT, "photo.jpg");
    let (_, other) = Keyfile::create(PASSPHRASE).unwrap();
    let moved = Placement {
        parent: "parent-2",
        ..AT
    };
    let swapped = Placement {
        item: "item-2",
        ..AT
    };

    for (case, refused) in [
        ("another folder", key().open_name(moved, &sealed)),
        ("another item", key().open_name(swapped, &sealed)),
        ("another key", other.open_name(AT, &sealed)),
    ] {
        assert!(matches!(refused, Err(Error::Tampered)), "{case}");
    }
    assert!(matches!(
        key().open_name(AT, "not sealed"),
        Err(Error::Malformed(_))
    ));
}

#[test]
fn a_kept_key_seals_like_the_original() {
    let kept = serde_json::to_string(key()).unwrap();
    let restored: LockerKey = serde_json::from_str(&kept).unwrap();

    assert_eq!(restored.id(), key().id());
    assert_eq!(
        restored
            .open_name(AT, &key().seal_name(AT, "notes.txt"))
            .unwrap(),
        "notes.txt"
    );
}
