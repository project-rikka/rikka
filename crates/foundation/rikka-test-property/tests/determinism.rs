use std::sync::Mutex;
use std::thread;

use rikka_test_property::{Property, Source};

fn seen_by(test: &str, cases: usize) -> Vec<(u64, Vec<u8>)> {
    let test = test.to_owned();
    thread::Builder::new()
        .name(test)
        .spawn(move || {
            let seen = Mutex::new(Vec::new());
            Property::new().cases(cases).check(
                |source| (source.int(..), source.bytes(0..=8)),
                |value| seen.lock().expect("unpoisoned").push(value),
            );
            seen.into_inner().expect("unpoisoned")
        })
        .expect("spawns")
        .join()
        .expect("property passes")
}

#[test]
fn same_test_sees_same_cases() {
    assert_eq!(seen_by("first", 64), seen_by("first", 64));
}

#[test]
fn other_tests_see_other_cases() {
    assert_ne!(seen_by("first", 64), seen_by("second", 64));
}

#[test]
fn first_case_is_the_simplest_and_counts_are_kept() {
    let seen = seen_by("first", 20);
    assert_eq!(seen.len(), 20);
    assert_eq!(seen[0], (0, Vec::new()));
}

#[test]
fn seeded_sources_repeat_their_values() {
    let values = |seed| {
        let mut source = Source::from_seed(seed);
        (0..32).map(|_| source.int(0..1000u32)).collect::<Vec<_>>()
    };
    assert_eq!(values(7), values(7));
    assert_ne!(values(7), values(8));
}
