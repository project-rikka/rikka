use std::sync::Arc;

use rikka_file_operations::{Error, Resolution, Task};

use crate::support::{Guarded, Sandbox, read, wait_for_denial};

fn guarded(sandbox: &Sandbox, grants: bool) -> Arc<Guarded> {
    Arc::new(Guarded::new(sandbox.at("protected"), grants))
}

#[test]
fn refused_copy_follows_the_answer() {
    let cases = [
        (Resolution::Elevate, false, true),
        (Resolution::Skip, true, false),
    ];
    for (answer, remember, lands) in cases {
        let sandbox = Sandbox::new();
        sandbox.file("src/one.txt", b"one");
        sandbox.file("src/two.txt", b"two");
        sandbox.dir("protected");

        let operation = rikka_file_operations::run(
            guarded(&sandbox, true),
            Task::Copy {
                sources: vec![sandbox.at("src/one.txt"), sandbox.at("src/two.txt")],
                into: sandbox.at("protected"),
            },
        );
        let denial = wait_for_denial(&operation);
        operation.resolve(answer, remember);
        let outcome = operation.wait();

        assert_eq!(denial.at, sandbox.at("protected/one.txt"), "{answer:?}");
        assert!(!denial.permanent, "{answer:?}");
        assert_eq!(outcome.failures.is_empty(), lands, "{answer:?}");
        assert_eq!(
            sandbox.at("protected/one.txt").exists(),
            lands,
            "{answer:?}"
        );
        assert_eq!(
            sandbox.at("protected/two.txt").exists(),
            lands,
            "{answer:?}"
        );
    }
}

#[test]
fn dismissed_elevation_stops_asking() {
    let sandbox = Sandbox::new();
    sandbox.file("src/one.txt", b"one");
    sandbox.file("src/two.txt", b"two");
    sandbox.dir("protected");

    let operation = rikka_file_operations::run(
        guarded(&sandbox, false),
        Task::Copy {
            sources: vec![sandbox.at("src/one.txt"), sandbox.at("src/two.txt")],
            into: sandbox.at("protected"),
        },
    );
    wait_for_denial(&operation);
    operation.resolve(Resolution::Elevate, false);
    let outcome = operation.wait();

    assert_eq!(outcome.failures.len(), 2, "{:?}", outcome.failures);
    assert!(
        outcome
            .failures
            .iter()
            .all(|failure| matches!(failure.error, Error::Denied { .. })),
        "{:?}",
        outcome.failures
    );
    assert!(sandbox.names("protected").is_empty());
}

#[test]
fn standing_elevation_deletes_without_asking() {
    let sandbox = Sandbox::new();
    sandbox.file("protected/doomed/inner/file.txt", b"gone");

    let operation = rikka_file_operations::run(
        guarded(&sandbox, true),
        Task::Delete {
            items: vec![sandbox.at("protected/doomed")],
        },
    );
    operation.resolve(Resolution::Elevate, true);
    let outcome = operation.wait();

    assert!(outcome.failures.is_empty(), "{:?}", outcome.failures);
    assert!(!sandbox.at("protected/doomed").exists());
}

#[test]
fn refused_trash_erases_after_consent() {
    let sandbox = Sandbox::new();
    sandbox.file("protected/old/file.txt", b"old");

    let operation = rikka_file_operations::run(
        guarded(&sandbox, true),
        Task::Trash {
            items: vec![sandbox.at("protected/old")],
        },
    );
    let denial = wait_for_denial(&operation);
    operation.resolve(Resolution::Elevate, false);
    let outcome = operation.wait();

    assert!(denial.permanent);
    assert!(outcome.failures.is_empty(), "{:?}", outcome.failures);
    assert!(outcome.placed.is_empty(), "{:?}", outcome.placed);
    assert!(!sandbox.at("protected/old").exists());
}

#[test]
fn refused_source_is_read_after_elevation() {
    let sandbox = Sandbox::new();
    sandbox.file("protected/secret.txt", b"secret");
    sandbox.dir("dst");

    let operation = rikka_file_operations::run(
        guarded(&sandbox, true),
        Task::Copy {
            sources: vec![sandbox.at("protected/secret.txt")],
            into: sandbox.at("dst"),
        },
    );
    let denial = wait_for_denial(&operation);
    operation.resolve(Resolution::Elevate, false);
    let outcome = operation.wait();

    assert_eq!(denial.at, sandbox.at("protected/secret.txt"));
    assert!(outcome.failures.is_empty(), "{:?}", outcome.failures);
    assert_eq!(read(&sandbox.at("dst/secret.txt")), b"secret");
}
