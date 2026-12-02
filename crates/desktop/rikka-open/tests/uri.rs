use std::path::PathBuf;

use rikka_open::uri_to_path;

#[test]
fn only_local_file_uris_become_paths() {
    let here = Some(PathBuf::from("/home/a/b.png"));
    for uri in [
        "file:///home/a/b.png",
        "file://localhost/home/a/b.png",
        "FILE://LOCALHOST/home/a/b.png",
    ] {
        assert_eq!(uri_to_path(uri), here, "{uri}");
    }
    for uri in [
        "https://example.invalid/a.png",
        "file://elsewhere/a.png",
        "/home/a/b.png",
    ] {
        assert_eq!(uri_to_path(uri), None, "{uri}");
    }
}
