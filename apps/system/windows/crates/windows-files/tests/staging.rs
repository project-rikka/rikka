use std::fs;

use windows_files::Staging;

#[test]
fn staging_starts_empty_and_clears_on_drop() {
    let folder = tempfile::tempdir().unwrap();
    let leftover = folder.path().join(".staging/runner");
    fs::create_dir_all(leftover.join("stale")).unwrap();
    let staging = Staging::claim(folder.path(), "runner").unwrap();
    assert!(!staging.path().exists());
    fs::create_dir_all(staging.path().join("fresh")).unwrap();
    let path = staging.path().to_owned();
    drop(staging);
    assert!(!path.exists());
}
