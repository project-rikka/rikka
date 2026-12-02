use std::path::Path;

use rikka_nix_journal::{Error, Journal, LINE_BYTES, Written};
use rikka_nix_protocol::{Action, Operation, PageRecord, RunId, RunState};

const APPLY: Operation = Operation::Apply {
    action: Action::Switch,
};

fn opened(folder: &Path) -> Journal {
    let opened = Journal::open(folder).expect("the folder opens");
    assert!(opened.rejected.is_empty(), "{:?}", opened.rejected);
    opened.journal
}

fn done(generation: u32) -> RunState {
    RunState::Done {
        generation: Some(generation),
    }
}

#[test]
fn transcript_pages_back_what_was_written() {
    let folder = tempfile::tempdir().expect("a scratch folder");
    let mut journal = opened(folder.path());
    let (run, mut transcript) = journal.begin(APPLY).expect("a run begins");

    let written: Vec<Written> = ["building", "", "hello> world"]
        .into_iter()
        .map(|line| {
            transcript
                .append(line)
                .expect("it writes")
                .expect("there is room")
        })
        .collect();
    assert_eq!(
        written.iter().map(|line| line.offset).collect::<Vec<_>>(),
        [0, 9, 10]
    );

    assert_eq!(
        journal.page(run.id, 0).expect("it reads"),
        PageRecord {
            lines: vec![
                "building".to_owned(),
                String::new(),
                "hello> world".to_owned()
            ],
            next: 23,
            end: true,
        }
    );
    assert_eq!(
        journal
            .page(run.id, written[2].offset)
            .expect("it reads")
            .lines,
        ["hello> world"]
    );
    assert!(matches!(
        journal.page(run.id, 3),
        Err(Error::Offset { offset: 3, .. })
    ));
    assert!(matches!(
        journal.page(RunId::new(1), 0),
        Err(Error::UnknownRun(_))
    ));
}

#[test]
fn written_lines_are_single_and_capped() {
    let folder = tempfile::tempdir().expect("a scratch folder");
    let mut journal = opened(folder.path());
    let (run, mut transcript) = journal.begin(APPLY).expect("a run begins");

    let long = transcript
        .append(&"é".repeat(LINE_BYTES))
        .expect("it writes")
        .expect("there is room");
    assert!(long.text.len() <= LINE_BYTES);
    assert!(long.text.ends_with('…'));
    let split = transcript
        .append("first\nsecond\r")
        .expect("it writes")
        .expect("there is room");
    assert_eq!(split.text, "first second ");

    assert_eq!(
        journal.page(run.id, 0).expect("it reads").lines,
        [long.text, split.text]
    );
}

#[test]
fn reopening_marks_unfinished_runs_interrupted() {
    let folder = tempfile::tempdir().expect("a scratch folder");
    let (finished, unfinished) = {
        let mut journal = opened(folder.path());
        let (finished, _) = journal.begin(APPLY).expect("a run begins");
        journal.finish(finished.id, done(42)).expect("it finishes");
        let (unfinished, _) = journal.begin(APPLY).expect("a run begins");
        (finished.id, unfinished.id)
    };

    let journal = opened(folder.path());
    let runs: Vec<_> = journal.runs().collect();
    assert_eq!(runs.len(), 2);
    assert_eq!(runs[0].id, unfinished);
    assert_eq!(runs[0].state, RunState::Interrupted);
    assert!(runs[0].finished.is_some());
    assert_eq!(runs[1].id, finished);
    assert_eq!(runs[1].state, done(42));
}
