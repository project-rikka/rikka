use std::path::{Path, PathBuf};

use rikka_fs::with_extension;

#[test]
fn with_extension_appends_only_a_missing_extension() {
    let cases = [
        ("scene", "scene.ranimate"),
        ("scene.ranimate", "scene.ranimate"),
        ("scene.RAnimate", "scene.RAnimate"),
        ("scene.v2", "scene.v2.ranimate"),
        ("/home/me/take", "/home/me/take.ranimate"),
    ];
    for (path, expected) in cases {
        assert_eq!(
            with_extension(Path::new(path), "ranimate"),
            PathBuf::from(expected),
            "{path}"
        );
    }
}
