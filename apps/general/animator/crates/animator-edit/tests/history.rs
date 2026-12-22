use animator_edit::{Change, History, Key, Since};
use animator_motion::{MorphKey, Take};
use rikka_mmd::VmdCurve;

fn change(frame: u32) -> Change {
    Change::laying(
        &Take::default(),
        vec![Key::Morph(MorphKey {
            morph: "あ".into(),
            frame,
            weight: 1.0,
            curve: VmdCurve::LINEAR,
        })],
    )
}

fn subjects(edits: Option<Vec<(i32, Change)>>) -> Vec<i32> {
    edits
        .unwrap_or_default()
        .into_iter()
        .map(|(subject, _)| subject)
        .collect()
}

#[test]
fn grouped_changes_undo_together() {
    let mut history = History::default();
    history.record(1, change(0));
    history.record_in(Some(7), 1, change(3));
    history.record_in(Some(7), 2, change(4));
    history.record(3, change(8));
    history.record_in(Some(7), 2, change(9));
    assert_eq!(
        subjects(history.undo()),
        [2],
        "an edit in between splits them"
    );
    assert_eq!(subjects(history.undo()), [3]);
    assert_eq!(subjects(history.undo()), [1, 2]);
    assert_eq!(subjects(history.redo()), [1, 2]);
    history.forget(1);
    assert_eq!(subjects(history.undo()), [2]);
    assert!(!history.can_undo());
}

#[test]
fn gesture_merges_into_one_step_until_sealed() {
    let mut history = History::default();
    let mut merged = 0;
    for frame in [1, 2, 3] {
        history.record_gesture(4, 1, change(frame), |_, _| merged += 1);
    }
    assert_eq!(merged, 2);
    history.seal();
    history.record_gesture(4, 1, change(6), |_, _| merged += 1);
    history.record_gesture(4, 2, change(7), |_, _| merged += 1);
    assert_eq!(merged, 2, "a sealed step or another subject starts anew");
    assert_eq!(subjects(history.undo()), [2]);
    assert_eq!(subjects(history.undo()), [1]);
    assert_eq!(subjects(history.undo()), [1]);
    assert!(!history.can_undo());
}

#[test]
fn position_returns_with_undo_and_moves_with_every_change() {
    let mut history = History::default();
    let clean = history.position();
    history.record(1, change(0));
    let saved = history.position();
    assert_ne!(saved, clean);
    history.record_in(Some(5), 1, change(1));
    let grouped = history.position();
    history.record_in(Some(5), 2, change(2));
    assert_ne!(history.position(), grouped, "growing a step moves it");
    history.undo();
    assert_eq!(history.position(), saved);
    history.redo();
    history.undo();
    assert_eq!(history.position(), saved);
    history.forget(2);
    assert_ne!(history.position(), saved, "forgetting cannot be undone");
    let forgotten = history.position();
    history.clear();
    assert!(!history.can_undo());
    assert_ne!(history.position(), forgotten);
}

#[test]
fn a_rollback_leaves_no_trace_and_keeps_what_was_undone() {
    let mut history = History::default();
    history.record(1, change(0));
    history.record(2, change(1));
    history.undo();
    let standing = history.position();
    let savepoint = history.savepoint();
    history.record_in(Some(9), 3, change(2));
    history.record_in(Some(9), 4, change(3));
    assert!(!history.can_redo());
    assert_eq!(subjects(Some(history.rollback(savepoint))), [3, 4]);
    assert_eq!(history.position(), standing);
    assert_eq!(subjects(history.redo()), [2]);
}

#[test]
fn since_tells_the_steps_recorded_after_a_position() {
    let mut history = History::default();
    history.record(1, change(0));
    let seen = history.position();
    assert!(history.since(seen).is_none());
    history.record_in(Some(3), 2, change(1));
    history.name(3, "Wave");
    history.record(1, change(2));
    match history.since(seen) {
        Some(Since::Made(steps)) => {
            let names: Vec<Option<&str>> = steps.iter().map(|step| step.name).collect();
            assert_eq!(names, [Some("Wave"), None]);
        }
        Some(Since::Moved) | None => panic!("two steps were made"),
    }
    for _ in 0..3 {
        history.undo();
    }
    assert!(matches!(history.since(seen), Some(Since::Moved)));
    assert_eq!(history.future().count(), 3);
}
