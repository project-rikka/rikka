use std::fs;
use std::os::unix::fs::symlink;

use windows_files::disk_usage;

#[test]
fn usage_counts_hard_links_once_and_never_follows_symlinks() {
    let folder = tempfile::tempdir().unwrap();
    let tree = folder.path().join("tree");
    fs::create_dir_all(tree.join("nested")).unwrap();
    let alone = disk_usage(&tree).unwrap();
    fs::write(tree.join("nested/data"), vec![7; 64 * 1024]).unwrap();
    let with_file = disk_usage(&tree).unwrap();
    assert!(with_file >= alone + 64 * 1024);
    fs::hard_link(tree.join("nested/data"), tree.join("linked")).unwrap();
    let outside = folder.path().join("outside");
    fs::write(&outside, vec![1; 256 * 1024]).unwrap();
    symlink(&outside, tree.join("pointer")).unwrap();
    let linked = disk_usage(&tree).unwrap();
    assert!(linked < with_file + 64 * 1024);
}

#[test]
fn usage_of_a_missing_path_is_zero() {
    let folder = tempfile::tempdir().unwrap();
    assert_eq!(disk_usage(&folder.path().join("gone")).unwrap(), 0);
}
