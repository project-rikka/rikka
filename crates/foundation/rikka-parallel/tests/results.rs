use std::panic;
use std::thread;

use rikka_parallel::{Parallel, Threads};
use rikka_test_property::Property;

fn value(index: usize) -> u64 {
    (index as u64)
        .wrapping_mul(0x9e37_79b9_7f4a_7c15)
        .rotate_left(17)
}

#[test]
fn results_follow_input_order_for_any_length_thread_count_and_grain() {
    Property::new().cases(48).check(
        |source| {
            (
                source.int(0..=2_000usize),
                source.int(1..=64usize),
                source.int(1..=64usize),
            )
        },
        |(len, threads, grain)| follow_input_order(len, threads, grain),
    );
}

fn follow_input_order(len: usize, threads: usize, grain: usize) {
    let expected: Vec<u64> = (0..len).map(value).collect();
    let parallel = Parallel::new().threads(Threads::new(threads)).grain(grain);
    let ranges = parallel.ranges(len);
    assert!(
        len == 0 || ranges.iter().all(|range| !range.is_empty()),
        "{ranges:?}"
    );
    assert!(ranges.iter().cloned().flatten().eq(0..len), "{ranges:?}");
    assert_eq!(parallel.collect(len, value), expected, "collect");
    let mut filled = vec![0; len];
    parallel.fill(&mut filled, |index, slot| *slot = value(index));
    assert_eq!(filled, expected, "fill");
    let chunked = parallel
        .map_chunks(len, |range| range.map(value).collect::<Vec<_>>())
        .concat();
    assert_eq!(chunked, expected, "map_chunks");
    assert_eq!(parallel.map(0..len, value), expected, "map");
    let stateful = parallel.map_with(
        (0..len).collect::<Vec<_>>(),
        Vec::new,
        |seen: &mut Vec<usize>, index| {
            seen.push(index);
            value(index)
        },
    );
    assert_eq!(stateful, expected, "map_with");
}

#[test]
fn nested_calls_stay_on_the_worker_thread() {
    let outer = Parallel::new().threads(Threads::new(4));
    let inner = Parallel::new().threads(Threads::new(4));
    let checks = outer.map(0..4, |_| {
        let here = thread::current().id();
        inner
            .collect(256, |_| thread::current().id())
            .into_iter()
            .all(|id| id == here)
    });
    assert!(checks.into_iter().all(|same| same));
}

#[test]
fn caller_runs_first_share() {
    let caller = thread::current().id();
    let first = Parallel::new()
        .threads(Threads::new(8))
        .map_chunks(64, |range| (range.start, thread::current().id()))
        .into_iter()
        .find(|(start, _)| *start == 0)
        .map(|(_, id)| id);
    assert_eq!(first, Some(caller));
}

#[test]
fn share_panic_reaches_caller_and_pool_keeps_working() {
    let parallel = Parallel::new().threads(Threads::new(8));
    let outcome = panic::catch_unwind(|| {
        parallel.collect(64, |index| {
            assert!(index != 40, "share failed");
            index
        })
    });
    assert!(outcome.is_err());
    let expected: Vec<u64> = (0..512).map(value).collect();
    assert_eq!(parallel.collect(512, value), expected);
}

#[test]
fn concurrent_callers_get_their_own_results() {
    let parallel = Parallel::new().threads(Threads::new(8));
    let expected: Vec<u64> = (0..4_096).map(value).collect();
    thread::scope(|scope| {
        let callers: Vec<_> = (0..8)
            .map(|_| scope.spawn(|| (0..16).all(|_| parallel.collect(4_096, value) == expected)))
            .collect();
        for caller in callers {
            assert!(caller.join().expect("caller finished"));
        }
    });
}
