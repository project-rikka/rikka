use rikka_test_property::check;

use crate::support::{line, report};

fn threshold() {
    check(
        |source| source.int(0..=u64::MAX),
        |value| assert!(value < 1234),
    );
}

fn signed_threshold() {
    check(
        |source| source.int(i64::MIN..=i64::MAX),
        |value| assert!(value > -77),
    );
}

fn sum() {
    check(
        |source| source.vec(0..=10, |source| source.int(0..=1000u32)),
        |values| assert!(values.iter().sum::<u32>() <= 1000),
    );
}

fn duplicate() {
    check(
        |source| source.vec(0..=20, |source| source.int(0..=20u8)),
        |values| {
            let mut sorted = values.clone();
            sorted.sort_unstable();
            sorted.dedup();
            assert_eq!(sorted.len(), values.len());
        },
    );
}

fn non_ascii_text() {
    check(
        |source| source.string(0..=16),
        |text| assert!(text.is_ascii()),
    );
}

#[test]
fn shrinking_reaches_minimal_counterexamples() {
    let cases: [(&str, fn(), &str); 5] = [
        ("threshold", threshold, "1234"),
        ("signed threshold", signed_threshold, "-77"),
        ("sum", sum, "[1, 1000]"),
        ("duplicate", duplicate, "[0, 0]"),
        ("non-ascii text", non_ascii_text, "\"\\u{80}\""),
    ];
    for (name, property, minimal) in cases {
        let report = report(property);
        assert_eq!(line(&report, "input: "), minimal, "{name}:\n{report}");
    }
}

#[test]
fn shrinking_keeps_the_failing_panic_message() {
    let report = report(|| {
        check(
            |source| source.bytes(0..=64),
            |bytes| assert!(!bytes.contains(&0xAB), "found the marker"),
        )
    });
    assert_eq!(line(&report, "input: "), "[171]");
    assert!(
        line(&report, "panic: ").starts_with("found the marker at "),
        "{report}"
    );
}
