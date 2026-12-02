use std::path::{Path, PathBuf};

use ade_thread::{Store, Thread};

fn going(text: &str) -> Thread {
    let mut thread = Thread::new();
    thread.push_ask(text);
    thread
}

fn read_back(folder: &Path, thread: &Thread) -> Thread {
    Store::new(folder)
        .read(thread.id())
        .expect("conversation should read back")
}

fn journal(folder: &Path, thread: &Thread) -> PathBuf {
    folder.join(thread.id()).join("turns.jsonl")
}

#[test]
fn saved_thread_round_trips_and_lists_summary() {
    let folder = tempfile::tempdir().expect("temp dir should be created");
    let store = Store::new(folder.path());
    let mut older = going("the first one");
    older.answer("done", Vec::new());
    std::thread::sleep(std::time::Duration::from_millis(2));
    let newer = going("the second one");
    store.keep(&older);
    store.keep(&newer);
    drop(store);

    assert_eq!(read_back(folder.path(), &older), older);
    let listed = Store::new(folder.path()).summaries();
    assert_eq!(listed.len(), 2);
    assert_eq!(listed[0].id(), newer.id(), "the one changed last leads");
    assert_eq!(listed[1].title(), "the first one");
    assert_eq!(listed[1].updated(), older.updated());
}

#[test]
fn truncated_journal_line_is_skipped() {
    let folder = tempfile::tempdir().expect("temp dir should be created");
    let store = Store::new(folder.path());
    let mut thread = going("go");
    thread.answer("done", Vec::new());
    store.keep(&thread);
    drop(store);

    let at = journal(folder.path(), &thread);
    let mut contents = std::fs::read_to_string(&at).expect("journal should exist");
    contents.push_str("{\"turn\":{\"speaker\":\"mod");
    std::fs::write(&at, contents).expect("file should be written");

    let read = read_back(folder.path(), &thread);
    assert_eq!(read.turns().len(), 2, "what was whole is still there");
    assert_eq!(read.turns()[1].body().text(), "done");
}
