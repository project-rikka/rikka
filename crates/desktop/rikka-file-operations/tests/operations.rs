use std::sync::Arc;

use rikka_file_operations::{Resolution, Task};

use crate::support::{Gate, Sandbox, finish, read, run, wait_for_conflict};

#[test]
fn copy_preserves_tree() {
    let sandbox = Sandbox::new();
    sandbox.file("src/one.txt", b"one");
    sandbox.file("src/deep/two.txt", b"two");
    sandbox.dir("dst");

    let outcome = finish(Task::Copy {
        sources: vec![sandbox.at("src")],
        into: sandbox.at("dst"),
    });

    assert!(outcome.failures.is_empty(), "{:?}", outcome.failures);
    assert_eq!(read(&sandbox.at("dst/src/one.txt")), b"one");
    assert_eq!(read(&sandbox.at("dst/src/deep/two.txt")), b"two");
    assert!(sandbox.at("src/one.txt").exists(), "source kept");
}

#[test]
fn move_removes_source() {
    let sandbox = Sandbox::new();
    sandbox.file("src/one.txt", b"one");
    sandbox.file("src/deep/two.txt", b"two");
    sandbox.dir("dst");

    let outcome = finish(Task::Move {
        sources: vec![sandbox.at("src")],
        into: sandbox.at("dst"),
    });

    assert!(outcome.failures.is_empty(), "{:?}", outcome.failures);
    assert_eq!(read(&sandbox.at("dst/src/deep/two.txt")), b"two");
    assert!(!sandbox.at("src").exists(), "source removed");
}

#[test]
fn conflict_answers_decide_target() {
    let cases = [
        (Resolution::Replace, b"arriving".as_slice()),
        (Resolution::Skip, b"already here".as_slice()),
    ];
    for (answer, expected) in cases {
        let sandbox = Sandbox::new();
        sandbox.file("src/note.txt", b"arriving");
        sandbox.file("dst/note.txt", b"already here");

        let operation = run(Task::Copy {
            sources: vec![sandbox.at("src/note.txt")],
            into: sandbox.at("dst"),
        });
        wait_for_conflict(&operation);
        operation.resolve(answer, false);
        operation.wait();

        assert_eq!(read(&sandbox.at("dst/note.txt")), expected, "{answer:?}");
        assert_eq!(read(&sandbox.at("src/note.txt")), b"arriving", "{answer:?}");
        assert_eq!(sandbox.names("dst"), ["note.txt"], "{answer:?}");
    }
}

#[test]
fn failures_collected_batch_continues() {
    let sandbox = Sandbox::new();
    sandbox.file("src/good.txt", b"good");
    sandbox.dir("dst");
    let missing = sandbox.at("src/never-existed.txt");

    let outcome = finish(Task::Copy {
        sources: vec![missing.clone(), sandbox.at("src/good.txt")],
        into: sandbox.at("dst"),
    });

    assert_eq!(read(&sandbox.at("dst/good.txt")), b"good");
    assert!(
        matches!(outcome.failures.as_slice(), [failure] if failure.at == missing),
        "{:?}",
        outcome.failures
    );
}

#[test]
fn cancel_mid_copy_leaves_no_partial_file() {
    let sandbox = Sandbox::new();
    let contents = vec![b'x'; 1024 * 1024];
    sandbox.file("src/big.bin", &contents);
    sandbox.file("dst/big.bin", b"the old one");
    let (gate, gated) = Gate::new();

    let operation = rikka_file_operations::run(
        Arc::new(gate),
        Task::Copy {
            sources: vec![sandbox.at("src/big.bin")],
            into: sandbox.at("dst"),
        },
    );
    operation.resolve(Resolution::Replace, true);
    gated.reading.recv().expect("the copy reads");
    operation.cancel();
    gated.resume.send(()).expect("the copy waits");
    let outcome = operation.wait();

    assert!(outcome.cancelled);
    assert_eq!(sandbox.names("dst"), ["big.bin"]);
    assert_eq!(read(&sandbox.at("dst/big.bin")), b"the old one");
    assert_eq!(read(&sandbox.at("src/big.bin")), contents);
}

#[test]
fn copy_into_itself_rejected() {
    let sandbox = Sandbox::new();
    sandbox.file("src/one.txt", b"one");
    sandbox.dir("src/inner");

    let outcome = finish(Task::Copy {
        sources: vec![sandbox.at("src")],
        into: sandbox.at("src/inner"),
    });

    assert_eq!(outcome.failures.len(), 1);
    assert!(!sandbox.at("src/inner/src").exists());
}

#[test]
fn replace_refused_by_folder_keeps_no_draft() {
    let sandbox = Sandbox::new();
    sandbox.file("src/note.txt", b"arriving");
    sandbox.file("dst/note.txt/inside.txt", b"a folder in the way");

    let operation = run(Task::Copy {
        sources: vec![sandbox.at("src/note.txt")],
        into: sandbox.at("dst"),
    });
    wait_for_conflict(&operation);
    operation.resolve(Resolution::Replace, false);
    let outcome = operation.wait();

    assert_eq!(outcome.failures.len(), 1);
    assert_eq!(sandbox.names("dst"), ["note.txt"]);
    assert_eq!(
        read(&sandbox.at("dst/note.txt/inside.txt")),
        b"a folder in the way"
    );
}

#[test]
fn delete_removes_tree_without_following_links() {
    let sandbox = Sandbox::new();
    sandbox.file("kept/precious.txt", b"precious");
    sandbox.file("doomed/inner/file.txt", b"gone");
    std::os::unix::fs::symlink(sandbox.at("kept"), sandbox.at("doomed/inner/to-kept"))
        .expect("a link");

    let outcome = finish(Task::Delete {
        items: vec![sandbox.at("doomed")],
    });

    assert!(outcome.failures.is_empty(), "{:?}", outcome.failures);
    assert!(!sandbox.at("doomed").exists());
    assert_eq!(read(&sandbox.at("kept/precious.txt")), b"precious");
}
