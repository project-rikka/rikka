use files_undo::{Direction, History, Kind};
use files_vfs::Task;

use crate::support::{Sandbox, read};

#[test]
fn undo_copy_trashes_only_copies_recoverably() {
    let sandbox = Sandbox::new("copy");
    sandbox.file("src/shared/new/inner.txt", b"new");
    sandbox.file("dst/shared/old.txt", b"old");
    let mut history = History::default();

    sandbox.perform(
        &mut history,
        Task::Copy {
            sources: vec![sandbox.at("src/shared")],
            into: sandbox.at("dst"),
        },
    );
    sandbox.reverse(&mut history, Direction::Undo);
    assert!(!sandbox.path("dst/shared/new").exists());
    assert_eq!(read(&sandbox.path("dst/shared/old.txt")), b"old");
    assert_eq!(read(&sandbox.path("src/shared/new/inner.txt")), b"new");

    sandbox.reverse(&mut history, Direction::Redo);
    assert_eq!(read(&sandbox.path("dst/shared/new/inner.txt")), b"new");
    assert_eq!(history.next(Direction::Undo), Some(Kind::Copy));
}
