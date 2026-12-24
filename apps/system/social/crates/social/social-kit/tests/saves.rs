use social_kit::{Address, Saved, Saves};

fn saved(url: &str, at: i64) -> Saved {
    Saved {
        service: "x".to_owned(),
        address: Address::new(Some("account".to_owned()), url),
        title: url.to_owned(),
        detail: String::new(),
        picture: None,
        at,
    }
}

fn urls(saves: &Saves) -> Vec<&str> {
    saves
        .items()
        .iter()
        .map(|saved| saved.address.url.as_str())
        .collect()
}

#[test]
fn saves_survive_reopening_newest_first() {
    let folder = tempfile::tempdir().expect("temporary folder");
    let mut saves = Saves::open(folder.path());
    assert!(saves.add(saved("https://x.com/a/status/1", 10)));
    assert!(saves.add(saved("https://x.com/a/status/2", 30)));
    assert!(saves.add(saved("https://x.com/a/status/3", 20)));
    saves.save().expect("saved");
    let reopened = Saves::open(folder.path());
    assert_eq!(
        urls(&reopened),
        [
            "https://x.com/a/status/2",
            "https://x.com/a/status/3",
            "https://x.com/a/status/1"
        ]
    );
}

#[test]
fn same_address_is_kept_once() {
    let folder = tempfile::tempdir().expect("temporary folder");
    let mut saves = Saves::open(folder.path());
    assert!(saves.add(saved("https://youtu.be/a", 1)));
    assert!(!saves.add(saved("https://youtu.be/a", 2)));
    let adopted = saves.adopt([
        saved("https://youtu.be/a", 3),
        saved("https://youtu.be/b", 4),
    ]);
    assert_eq!(adopted, 1);
    assert_eq!(urls(&saves), ["https://youtu.be/b", "https://youtu.be/a"]);
    assert!(saves.remove("https://youtu.be/a").is_some());
    assert!(!saves.contains("https://youtu.be/a"));
}

#[test]
fn unreadable_file_is_kept_aside() {
    let folder = tempfile::tempdir().expect("temporary folder");
    std::fs::write(folder.path().join("saves.json"), "not json").expect("written");
    let saves = Saves::open(folder.path());
    assert!(saves.items().is_empty());
    assert!(folder.path().join("saves.json.unreadable").exists());
}
