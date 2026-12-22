use std::fs;

use browser_filters::{FilterStore, subscriptions};

fn names(languages: &[&str]) -> Vec<&'static str> {
    subscriptions(languages)
        .into_iter()
        .map(|subscription| subscription.name)
        .collect()
}

#[test]
fn regional_lists_follow_the_languages_that_are_read() {
    let everywhere = names(&["en-US"]);
    let japanese = names(&["ja-JP", "en"]);
    assert_eq!(japanese[..everywhere.len()], everywhere);
    assert_eq!(japanese[everywhere.len()..], ["adguard-japanese"]);
}

#[test]
fn only_kept_lists_are_read() {
    let folder = tempfile::tempdir().expect("a folder");
    fs::write(folder.path().join("easylist.txt"), "||ads.test^").expect("a list");
    fs::write(folder.path().join("ublock-filters.txt"), "||more.test^").expect("a list");
    fs::write(folder.path().join("resources.json"), "[]").expect("the resources");
    let read = FilterStore::new(folder.path())
        .read(&subscriptions(&["en"]))
        .expect("the lists are read");
    assert_eq!(
        read.lists,
        [
            ("||ads.test^".to_owned(), false),
            ("||more.test^".to_owned(), true)
        ]
    );
    assert_eq!(read.resources, "[]");
}
