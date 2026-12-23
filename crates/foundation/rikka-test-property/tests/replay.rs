use std::process::Command;
use std::sync::Mutex;

use rikka_test_property::check;

use crate::support::{line, report};

const CHILD: &str = "replay::replayed_case_fails";

#[test]
fn stored_cases_run_first() {
    let seen = Mutex::new(Vec::new());
    check(
        |source| source.int(0..=u64::MAX),
        |value| seen.lock().expect("unpoisoned").push(value),
    );
    let seen = seen.into_inner().expect("unpoisoned");
    assert_eq!(seen[..3], [1234, 7, 0]);
}

#[test]
fn replayed_case_fails() {
    check(
        |source| source.int(0..=u64::MAX),
        |value| assert_ne!(value, 1234),
    );
}

#[test]
fn reproduction_line_replays_the_shrunk_case() {
    let report = report(|| {
        check(
            |source| source.int(0..=u64::MAX),
            |value| assert!(value < 1234),
        )
    });
    let replay = line(&report, "replay: ");
    let (assignment, command) = replay.split_once(' ').expect("replay names a command");
    assert!(
        command.starts_with("cargo rikka test -p rikka-test-property "),
        "{replay}"
    );
    let choices = assignment
        .rsplit('=')
        .next()
        .expect("assignment has choices");

    let child = Command::new(std::env::current_exe().expect("test binary"))
        .args(["--exact", CHILD, "--test-threads=1"])
        .env("RIKKA_PROPERTY_REPLAY", format!("{CHILD}={choices}"))
        .output()
        .expect("runs the test binary");

    let output = String::from_utf8_lossy(&child.stdout);
    assert!(!child.status.success(), "{output}");
    assert!(output.contains("failed on the replayed case"), "{output}");
    assert!(output.contains("input: 1234"), "{output}");
}
