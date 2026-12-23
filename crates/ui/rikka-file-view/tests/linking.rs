use std::path::{Path, PathBuf};

use rikka_file_view::linked_file;

#[test]
fn links_name_files_beside_the_page() {
    let page = Path::new("/project/docs/guide.md");
    for (target, expected) in [
        ("setup.md", Some("/project/docs/setup.md")),
        ("./a%20b.md#part", Some("/project/docs/a b.md")),
        ("../README.md", Some("/project/README.md")),
        ("file:///etc/hosts", Some("/etc/hosts")),
        ("#part", None),
        ("https://example.com/a.md", None),
    ] {
        assert_eq!(
            linked_file(page, target),
            expected.map(PathBuf::from),
            "{target}"
        );
    }
}
