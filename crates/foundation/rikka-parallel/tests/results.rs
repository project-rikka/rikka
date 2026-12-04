use std::thread;

use rikka_parallel::{Parallel, Threads};
use rikka_test_property::Property;

const NAME: &str = "rikka-parallel-test";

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
    let parallel = Parallel::new(NAME)
        .threads(Threads::new(threads))
        .grain(grain);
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
    let outer = Parallel::new(NAME).threads(Threads::new(4));
    let inner = Parallel::new("rikka-parallel-inner").threads(Threads::new(4));
    let checks = outer.map(0..4, |_| {
        let here = thread::current().id();
        inner
            .collect(256, |_| thread::current().id())
            .into_iter()
            .all(|id| id == here)
    });
    assert!(checks.into_iter().all(|same| same));
}
