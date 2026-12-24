use std::io::Write as _;
use std::os::unix::fs::MetadataExt;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use ade_thread::{Answer, Attachment, CallResult, Reply, Store, Thread, Unseen};
use rikka_llm::{Media, json};

use crate::support::PNG;

const OUTPUT: usize = 32 * 1024;
const CALLS: usize = 12;
const STEP_OVERHEAD: usize = 4 * 1024;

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

fn meta(folder: &Path, thread: &Thread) -> PathBuf {
    folder.join(thread.id()).join("meta.json")
}

fn file_at(path: &Path) -> (u64, u64) {
    let metadata = std::fs::metadata(path).expect("file should exist");
    (metadata.ino(), metadata.len())
}

fn kept_partial(store: &Store, thread: &mut Thread, answer: &Answer) {
    let (text, rounds) = answer.finished();
    thread.answer_partial(text, rounds);
    store.keep(thread);
    store
        .read(thread.id())
        .expect("conversation should read back");
}

fn worked(answer: &mut Answer, step: usize) {
    let id: Arc<str> = Arc::from(format!("call-{step}"));
    let pictured = match step {
        0 => vec![
            Attachment::new("shot.png", Media::Png, PNG.to_vec()).expect("picture should attach"),
        ],
        _ => Vec::new(),
    };
    for reply in [
        Reply::Delta(format!("Looking at part {step}. ")),
        Reply::Started {
            id: Arc::clone(&id),
            tool: Arc::from("Bash"),
            input: Arc::new(json!({ "command": format!("cat part-{step}") })),
        },
        Reply::Finished {
            id,
            result: CallResult {
                output: Arc::from("x".repeat(OUTPUT)),
                pictured,
                ..CallResult::default()
            },
        },
        Reply::TurnFinished { context_tokens: 0 },
    ] {
        answer.apply(&reply);
    }
}

#[test]
fn running_turn_appends_only_what_changed() {
    let folder = tempfile::tempdir().expect("temp dir should be created");
    let store = Store::new(folder.path());
    let mut thread = going("read every part");
    store.keep(&thread);
    store
        .read(thread.id())
        .expect("conversation should read back");
    let (journal_file, _) = file_at(&journal(folder.path(), &thread));
    let (meta_file, _) = file_at(&meta(folder.path(), &thread));

    let mut answer = Answer::new("scripted");
    for step in 0..CALLS {
        let (_, before) = file_at(&journal(folder.path(), &thread));
        worked(&mut answer, step);
        kept_partial(&store, &mut thread, &answer);
        let (file, after) = file_at(&journal(folder.path(), &thread));
        assert_eq!(file, journal_file, "step {step} replaced the journal");
        let grown = (after - before) as usize;
        assert!(
            grown < OUTPUT + STEP_OVERHEAD,
            "step {step} wrote {grown} bytes, more than its own call"
        );
    }
    for word in ["All ", "parts ", "read."] {
        answer.apply(&Reply::Delta(word.to_owned()));
        let (_, before) = file_at(&journal(folder.path(), &thread));
        kept_partial(&store, &mut thread, &answer);
        let (_, after) = file_at(&journal(folder.path(), &thread));
        assert!((after - before) < 256, "a streamed word rewrote the turn");
    }
    assert_eq!(
        file_at(&meta(folder.path(), &thread)).0,
        meta_file,
        "meta.json was replaced while the turn ran"
    );
    drop(store);

    let read = read_back(folder.path(), &thread);
    assert_eq!(read.all_turns(), thread.all_turns());

    let at = journal(folder.path(), &thread);
    let mut torn = std::fs::read(&at).expect("journal should exist");
    torn.extend_from_slice(b"{\"grown\":{\"at\":1,\"ke");
    std::fs::write(&at, torn).expect("file should be written");
    let read = read_back(folder.path(), &thread);
    assert_eq!(
        read.all_turns(),
        thread.all_turns(),
        "a torn tail loses nothing"
    );
}

#[test]
fn reopened_thread_appends_its_next_turn() {
    let folder = tempfile::tempdir().expect("temp dir should be created");
    let mut thread = going("go");
    let mut answer = Answer::new("scripted");
    worked(&mut answer, 1);
    let (text, rounds) = answer.finish();
    thread.answer(text, rounds);
    let store = Store::new(folder.path());
    store.keep(&thread);
    drop(store);

    let store = Store::new(folder.path());
    let mut reopened = store
        .read(thread.id())
        .expect("conversation should read back");
    let (file, before) = file_at(&journal(folder.path(), &thread));
    reopened.push_ask("and again");
    store.keep(&reopened);
    let read = store
        .read(thread.id())
        .expect("conversation should read back");
    let (again, after) = file_at(&journal(folder.path(), &thread));

    assert_eq!(again, file, "the next turn rewrote the journal");
    assert!((after - before) < 1024, "only the new turn is written");
    assert_eq!(read.all_turns(), reopened.all_turns());
}

#[test]
fn saved_thread_round_trips_and_lists_summary() {
    let folder = tempfile::tempdir().expect("temp dir should be created");
    let store = Store::new(folder.path());
    let mut older = going("the first one");
    let newer = going("the second one");
    std::thread::sleep(std::time::Duration::from_millis(2));
    older.answer("done", Vec::new());
    older.compact("they asked for the first one");
    store.keep(&older);
    store.keep(&newer);
    drop(store);

    assert_eq!(read_back(folder.path(), &older), older);
    let listed = Store::new(folder.path()).summaries();
    assert_eq!(listed.len(), 2);
    assert_eq!(
        listed[0].id(),
        newer.id(),
        "the one the person wrote to last leads"
    );
    assert_eq!(listed[1].title(), "the first one");
    assert_eq!(listed[1].sent_at(), older.sent_at());
}

#[test]
fn unseen_mark_is_kept_until_cleared() {
    let folder = tempfile::tempdir().expect("temp dir should be created");
    let mut thread = going("look at this later");
    thread.answer("done", Vec::new());
    thread.set_unseen(Some(Unseen::Failed));
    let store = Store::new(folder.path());
    store.keep(&thread);
    drop(store);

    let store = Store::new(folder.path());
    assert_eq!(store.summaries()[0].unseen(), Some(Unseen::Failed));
    let mut reopened = store
        .read(thread.id())
        .expect("conversation should read back");
    assert_eq!(reopened.unseen(), Some(Unseen::Failed));
    reopened.set_unseen(None);
    store.keep(&reopened);
    drop(store);

    assert_eq!(Store::new(folder.path()).summaries()[0].unseen(), None);
    let written = std::fs::read_to_string(meta(folder.path(), &thread)).expect("meta should exist");
    assert!(!written.contains("unseen"), "a seen thread writes no mark");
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

#[test]
fn a_failed_write_costs_no_later_turn() {
    let folder = tempfile::tempdir().expect("temp dir should be created");
    let store = Store::new(folder.path());
    let mut thread = going("first");
    let settle = |thread: &mut Thread, text: &str| {
        let mut answer = Answer::new("scripted");
        answer.apply(&Reply::Delta(text.to_owned()));
        let (text, rounds) = answer.finished();
        thread.answer(text, rounds);
        store.keep(thread);
    };
    let (failing, failed) = std::sync::mpsc::channel();
    store.watch(move |error| failing.send(error).expect("the test listens"));
    settle(&mut thread, "one");
    store
        .read(thread.id())
        .expect("conversation should read back");

    let blobs = folder.path().join(thread.id()).join("blobs");
    std::fs::remove_dir_all(&blobs).expect("blobs should be removable");
    std::fs::write(&blobs, "in the way").expect("the way should be blocked");
    thread.push_ask("second");
    settle(&mut thread, "two");
    failed.recv().expect("the write should fail");
    let mut journal_file = std::fs::OpenOptions::new()
        .append(true)
        .open(journal(folder.path(), &thread))
        .expect("journal should open");
    journal_file
        .write_all(b"{\"turn\":{\"speaker\":\"per")
        .expect("a cut line should be written");
    std::fs::remove_file(&blobs).expect("the way should be free");

    thread.push_ask("third");
    settle(&mut thread, "three");
    drop(store);
    assert_eq!(
        read_back(folder.path(), &thread).all_turns(),
        thread.all_turns()
    );
}

#[test]
fn turn_with_calls_its_provider_ran_still_opens_and_replays() {
    let folder = tempfile::tempdir().expect("temp dir should be created");
    let store = Store::new(folder.path());
    let thread = going("what is new?");
    store.keep(&thread);
    store
        .read(thread.id())
        .expect("conversation should read back");

    let answered = json!({ "turn": {
        "speaker": "model",
        "text": "Rust 1.101 is out.",
        "model": "claude-opus-5-6",
        "at": 2,
        "rounds": [{
            "said": "Let me look. ",
            "calls": [{
                "id": "srvtoolu_1",
                "tool": "web_search",
                "input": { "query": "rust" },
                "output": "Rust — https://rust-lang.org",
                "failed": false,
                "hosted": true,
            }],
        }],
        "replay": {
            "pieces": [
                { "kind": "thought", "reasoning": { "text": "hm", "state": {
                    "vendor": "anthropic",
                    "payload": { "type": "thinking", "thinking": "hm", "signature": "s" },
                } } },
                { "kind": "text", "text": "Let me look. " },
                { "kind": "hosted", "hosted": { "vendor": "anthropic", "payload": {
                    "type": "server_tool_use", "id": "srvtoolu_1", "name": "web_search",
                    "input": { "query": "rust" },
                } } },
                { "kind": "text", "text": "Rust 1.101 is out." },
            ],
            "container": { "id": "container_1", "expires_at": 1 },
        },
    } });
    let mut lines = std::fs::OpenOptions::new()
        .append(true)
        .open(journal(folder.path(), &thread))
        .expect("journal should open");
    writeln!(lines, "{answered}").expect("journal should take a line");

    let reopened = read_back(folder.path(), &thread);
    let turns = reopened.all_turns();
    assert_eq!(turns.len(), 2);
    let body = turns[1].body();
    let call = &body.rounds()[0].calls()[0];
    assert_eq!(call.output(), Some("Rust — https://rust-lang.org"));

    let transcript = reopened.transcript("claude-opus-5-6");
    let [_, answer] = transcript.as_slice() else {
        panic!("{transcript:?}");
    };
    assert_eq!(answer.text(), "Let me look. \nRust 1.101 is out.");
    assert_eq!(answer.content().len(), 2);
}
