use rikka_nt_files::{Holder, RangeLock, RangeLocks};

const OWN: Holder = Holder { file: 1, key: 0 };
const OTHER: Holder = Holder { file: 2, key: 0 };

fn lock(holder: Holder, is_exclusive: bool) -> RangeLock {
    RangeLock {
        holder,
        start: 0,
        end: 1,
        is_exclusive,
    }
}

#[test]
fn admits_only_what_goes_together() {
    let same_file_with_key = Holder { key: 7, ..OWN };
    for (held, wanted, is_admitted) in [
        (lock(OWN, false), lock(OTHER, false), true),
        (lock(OWN, false), lock(OTHER, true), false),
        (lock(OWN, false), lock(OWN, true), false),
        (lock(OWN, true), lock(OTHER, false), false),
        (lock(OWN, true), lock(OWN, true), false),
        (lock(OWN, true), lock(OWN, false), true),
        (lock(OWN, true), lock(same_file_with_key, false), false),
    ] {
        let mut locks = RangeLocks::default();
        locks.add(held);
        assert_eq!(locks.admits(&wanted), is_admitted, "{held:?} {wanted:?}");
        let beside = RangeLock {
            start: 1,
            end: 2,
            ..wanted
        };
        assert!(locks.admits(&beside));
    }
}

#[test]
fn an_exclusive_lock_gives_way_to_the_shared_one_of_its_holder() {
    for shared_first in [false, true] {
        let mut locks = RangeLocks::default();
        let mut own = [lock(OWN, true), lock(OWN, false)];
        if shared_first {
            own.reverse();
        }
        own.into_iter().for_each(|lock| locks.add(lock));
        assert!(!locks.admits(&lock(OTHER, false)));
        assert!(locks.release(OWN, 0, 1));
        assert!(locks.admits(&lock(OTHER, false)));
        assert!(!locks.admits(&lock(OTHER, true)));
        assert!(locks.release(OWN, 0, 1));
        assert!(locks.admits(&lock(OTHER, true)));
        assert!(!locks.release(OWN, 0, 1));
    }
}

#[test]
fn keeps_others_from_the_bytes_until_the_file_is_closed() {
    let mut locks = RangeLocks::default();
    locks.add(lock(OWN, true));
    assert!(locks.bars(OTHER.file, 0, 4, false));
    assert!(!locks.bars(OTHER.file, 1, 4, true));
    assert!(!locks.bars(OWN.file, 0, 4, true));
    assert_eq!(locks.release_all(OWN.file), 1);
    assert!(locks.is_empty());
    locks.add(lock(OWN, false));
    assert!(!locks.bars(OTHER.file, 0, 4, false));
    assert!(locks.bars(OWN.file, 0, 4, true));
}
