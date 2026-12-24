use std::cell::RefCell;
use std::time::{Duration, Instant};

use launcher_sums::{Sums, is_sum};
use rikka_test_property::Property;

const PATIENCE: Duration = Duration::from_secs(4);

const PIECES: [&str; 34] = [
    "1", "2", "9999", "0.5", "1e400", " ", "+", "-", "*", "/", "^", "%", "!", "(", ")", "√",
    "sin ", "to ", "in ", "km", "kg", "hex", "x", "=", "=>", "\\x.", ":", ",", "\"a\"", "0x",
    "mod ", "|", "<<", ";",
];

#[test]
fn sums_are_recognised_and_answered() {
    let mut sums = Sums::default();
    for (sum, answer) in [
        ("1 + 2", Some("3")),
        ("2^10", Some("1024")),
        ("5 km to m", Some("5000 m")),
        ("12", None),
        ("1 +", None),
    ] {
        assert_eq!(sums.answer(sum, || false).as_deref(), answer, "{sum}");
    }
    assert!(is_sum("1 + 2") && is_sum("5 km to m"));
    assert!(!is_sum("firefox") && !is_sum("notes 2026"));
}

#[test]
fn deeply_nested_sums_are_answered_or_given_up_on() {
    let mut sums = Sums::default();
    for depth in [12, 340, 511, 1000, 100_000] {
        for sum in [
            "(".repeat(depth) + "1" + &")".repeat(depth),
            "(".repeat(depth) + "1",
            "-".repeat(depth) + "1",
            "1^".repeat(depth) + "1",
            "1+".repeat(depth) + "1",
            "√".repeat(depth) + "1",
            "(\\x. x x) ".repeat(depth) + "1",
        ] {
            let started = Instant::now();
            let _ = sums.answer(&sum, || false);
            assert!(started.elapsed() < PATIENCE, "{:?}", started.elapsed());
        }
    }
}

#[test]
fn any_sum_ends_in_time() {
    let sums = RefCell::new(Sums::default());
    Property::new().cases(1024).check(
        |source| source.vec(0..=16, |source| source.pick(&PIECES)).concat(),
        |sum| {
            let started = Instant::now();
            let _ = sums.borrow_mut().answer(&sum, || false);
            assert!(started.elapsed() < PATIENCE, "{:?}", started.elapsed());
        },
    );
}
