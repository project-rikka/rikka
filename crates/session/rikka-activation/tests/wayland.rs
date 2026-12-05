use std::os::fd::OwnedFd;

use rikka_activation::{Error, WaylandSocket};

#[test]
fn bound_sockets_are_locked_and_adopted_ones_leave_the_files() {
    let runtime = tempfile::tempdir().expect("temp dir should be created");
    unsafe { std::env::set_var("XDG_RUNTIME_DIR", runtime.path()) };

    let bound = WaylandSocket::bind("machine-0").expect("the name should be free");
    assert_eq!(bound.path(), runtime.path().join("machine-0"));
    assert!(matches!(
        WaylandSocket::bind("machine-0"),
        Err(Error::Locked(_))
    ));

    let handed = OwnedFd::from(
        bound
            .listener()
            .try_clone()
            .expect("socket should duplicate"),
    );
    let adopted = WaylandSocket::adopt(handed).expect("the handed socket should be adopted");
    assert_eq!(adopted.name(), "machine-0");
    drop(adopted);
    assert!(runtime.path().join("machine-0").exists());

    drop(bound);
    assert!(!runtime.path().join("machine-0").exists());
    assert!(!runtime.path().join("machine-0.lock").exists());
}
