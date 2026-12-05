use crate::support::store;

#[test]
fn shared_locks_coexist_and_exclude_offline_edits() {
    let store = store();
    let prefix = store.prefixes.create("Locks").expect("created").prefix;
    let first = prefix.try_lock_shared().expect("lockable").expect("free");
    let second = prefix.try_lock_shared().expect("lockable").expect("shared");
    assert!(prefix.try_lock_exclusive().expect("lockable").is_none());
    drop(first);
    assert!(prefix.try_lock_exclusive().expect("lockable").is_none());
    drop(second);
    let exclusive = prefix
        .try_lock_exclusive()
        .expect("lockable")
        .expect("free");
    assert_eq!(exclusive.prefix(), &prefix);
    assert!(prefix.try_lock_shared().expect("lockable").is_none());
    drop(exclusive);
    assert!(prefix.lock_shared().is_ok());
}
