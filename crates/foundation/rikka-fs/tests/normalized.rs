use std::path::{Path, PathBuf};

use rikka_fs::normalized;

#[test]
fn normalized_resolves_dots_without_leaving_the_root() {
    let cases = [
        ("/a/./b", "/a/b"),
        ("/a/b/../c", "/a/c"),
        ("/../../a", "/a"),
        ("a/../../b", "../b"),
        ("../../a", "../../a"),
    ];
    for (path, expected) in cases {
        assert_eq!(
            normalized(Path::new(path)),
            PathBuf::from(expected),
            "{path}"
        );
    }
}
