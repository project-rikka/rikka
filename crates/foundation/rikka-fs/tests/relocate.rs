use std::fs;
use std::path::{Path, PathBuf};

use rikka_fs::{Catalog, Relocation, locate, relative_path};

fn touch(path: &Path) {
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(path, b"").unwrap();
}

#[test]
fn relative_path_climbs_to_the_shared_folder() {
    let cases = [
        ("/a/b/c.pmx", "/a/b", Some("c.pmx")),
        ("/a/x/c.pmx", "/a/b/d", Some("../../x/c.pmx")),
        ("relative/c.pmx", "/a", None),
    ];
    for (path, folder, expected) in cases {
        assert_eq!(
            relative_path(Path::new(path), Path::new(folder)),
            expected.map(PathBuf::from),
            "{path} from {folder}"
        );
    }
}

#[test]
fn locate_prefers_the_recorded_file_then_the_relative_one() {
    let root = tempfile::tempdir().unwrap();
    let folder = root.path().join("scene");
    let beside = folder.join("models/figure.pmx");
    touch(&beside);
    let moved_away = root.path().join("gone/figure.pmx");

    let found = locate(&moved_away, Some(Path::new("models/figure.pmx")), &folder);
    assert_eq!(found, fs::canonicalize(&beside).unwrap());

    touch(&moved_away);
    let found = locate(&moved_away, Some(Path::new("models/figure.pmx")), &folder);
    assert_eq!(found, moved_away);

    let lost = root.path().join("lost.pmx");
    assert_eq!(locate(&lost, Some(Path::new("nowhere.pmx")), &folder), lost);
}

#[test]
fn relocation_rebases_siblings_by_the_found_file() {
    let relocation = Relocation::between(
        Path::new("/old/project/models/one.pmx"),
        Path::new("/new/place/project/models/one.pmx"),
    )
    .unwrap();
    assert_eq!(
        relocation.candidates(Path::new("/old/project/sounds/song.wav")),
        [
            PathBuf::from("/new/place/project/sounds/song.wav"),
            PathBuf::from("/new/place/project/models/song.wav"),
        ]
    );
}

#[test]
fn catalog_finds_wanted_names_ranked_by_shared_folders() {
    let root = tempfile::tempdir().unwrap();
    let near = root.path().join("project/models/Figure.PMX");
    let far = root.path().join("other/figure.pmx");
    touch(&near);
    touch(&far);
    touch(&root.path().join(".hidden/figure.pmx"));
    let original = Path::new("/somewhere/project/models/figure.pmx");

    let catalog = Catalog::scan(root.path(), [original]).unwrap();

    assert_eq!(catalog.find(original), [near, far]);
    assert_eq!(catalog.unreadable(), 0);
}
