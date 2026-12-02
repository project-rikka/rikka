use rikka_file_operations::{Error, Local, Store};

use crate::support::{Sandbox, read};

#[test]
fn rename_never_replaces() {
    let sandbox = Sandbox::new();
    let one = sandbox.file("one", b"one");
    sandbox.file("two", b"precious");
    let lower = sandbox.file("readme.md", b"lower");
    let upper = sandbox.file("README.md", b"upper");

    assert!(matches!(
        Local.rename(&one, "two"),
        Err(Error::Exists { .. })
    ));
    assert!(matches!(
        Local.rename(&upper, "readme.md"),
        Err(Error::Exists { .. })
    ));
    assert!(matches!(
        Local.rename(&one, "../escaped"),
        Err(Error::BadName { .. })
    ));
    assert_eq!(read(&sandbox.at("two")), b"precious");
    assert_eq!(read(&lower), b"lower");
    assert_eq!(read(&upper), b"upper");
}

#[test]
fn delete_symlink_keeps_target() {
    let sandbox = Sandbox::new();
    sandbox.file("real/inside", b"x");
    std::os::unix::fs::symlink(sandbox.at("real"), sandbox.at("link")).expect("a link");

    Local.delete(&sandbox.at("link")).expect("the link deleted");

    assert!(sandbox.at("real/inside").exists());
    assert!(sandbox.at("link").symlink_metadata().is_err());
}
