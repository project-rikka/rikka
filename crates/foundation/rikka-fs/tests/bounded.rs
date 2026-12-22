use std::io::ErrorKind;

#[test]
fn only_regular_files_within_the_limit_are_read() {
    let folder = tempfile::tempdir().unwrap();
    let path = folder.path().join("file");
    std::fs::write(&path, b"12345").unwrap();
    assert_eq!(rikka_fs::read_at_most(&path, 5).unwrap(), b"12345");
    let refused = |path: &std::path::Path, most| rikka_fs::read_at_most(path, most).unwrap_err();
    assert_eq!(refused(&path, 4).kind(), ErrorKind::FileTooLarge);
    assert_eq!(
        refused(&folder.path().join("none"), 4).kind(),
        ErrorKind::NotFound
    );
    if cfg!(unix) {
        let endless = std::path::Path::new("/dev/zero");
        assert_eq!(refused(endless, 1 << 20).kind(), ErrorKind::InvalidInput);
    }
}
