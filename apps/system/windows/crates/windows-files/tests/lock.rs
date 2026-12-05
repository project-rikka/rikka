use windows_files::{Lock, LockMode};

#[test]
fn shared_locks_coexist_and_exclude_writers() {
    let folder = tempfile::tempdir().unwrap();
    let path = folder.path().join(".lock");
    let first = Lock::acquire(&path, LockMode::Shared).unwrap();
    let second = Lock::try_acquire(&path, LockMode::Shared).unwrap();
    assert!(second.is_some());
    assert!(
        Lock::try_acquire(&path, LockMode::Exclusive)
            .unwrap()
            .is_none()
    );
    drop(first);
    drop(second);
    let exclusive = Lock::try_acquire(&path, LockMode::Exclusive).unwrap();
    assert_eq!(exclusive.map(|lock| lock.mode()), Some(LockMode::Exclusive));
}

#[test]
fn keyed_lock_excludes_same_key_only() {
    let folder = tempfile::tempdir().unwrap();
    let held = Lock::keyed(folder.path(), "sniper").unwrap();
    let held_path = held.path().to_owned();
    assert!(
        Lock::try_acquire(&held_path, LockMode::Exclusive)
            .unwrap()
            .is_none()
    );
    let other = Lock::keyed(folder.path(), "steamrt4").unwrap();
    assert_ne!(other.path(), held_path);
}
