use std::fs;
use std::io::ErrorKind;

use rikka_fs::create_unused;

#[test]
fn create_unused_skips_taken_names_without_touching_them() {
    let folder = tempfile::tempdir().unwrap();
    let taken = folder.path().join("shot.png");
    fs::write(&taken, "kept").unwrap();
    let candidates = [taken.clone(), folder.path().join("shot (2).png")];

    let (created, _file) = create_unused(candidates.clone()).unwrap();
    assert_eq!(created, candidates[1]);
    assert_eq!(fs::read_to_string(&taken).unwrap(), "kept");

    let exhausted = create_unused(candidates).unwrap_err();
    assert_eq!(exhausted.kind(), ErrorKind::AlreadyExists);
    assert_eq!(fs::read_to_string(&taken).unwrap(), "kept");
}
