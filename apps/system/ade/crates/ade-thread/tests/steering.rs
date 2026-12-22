use std::time::Duration;

use ade_thread::{Ask, Speaker, Store, Thread};
use ade_tools::WRITE;
use rikka_llm::json;
use rikka_test_llm::Scripted;

use crate::support::{Watched, connected_model, project, tool};

#[tokio::test]
async fn message_sent_mid_run_counts_from_when_it_was_sent() {
    let (_folder, assistant) = project();
    let threads = tempfile::tempdir().expect("temp dir should be created");
    let scripted = Scripted::new();
    scripted.says("Hello.").says("Hello again.");

    let store = Store::new(threads.path());
    let mut watched = Watched::new(assistant);
    watched.desk.keep_in(store.clone());
    let replies = watched
        .desk
        .ask(connected_model(&scripted), "hi")
        .expect("agent should build");
    tokio::time::sleep(Duration::from_millis(2)).await;
    let ask = Ask::new("and again");
    let sent_at = ask.sent_at();
    assert!(watched.desk.thread().sent_at() < sent_at);
    watched.desk.interject(ask).expect("run should take it");
    assert_eq!(watched.desk.thread().sent_at(), sent_at);

    tokio::time::sleep(Duration::from_millis(2)).await;
    watched.drive(replies).await;
    let thread = watched.desk.thread();
    assert!(
        thread
            .turns()
            .iter()
            .any(|turn| turn.speaker() == Speaker::User && turn.at() > sent_at),
        "the model hears it later than it was sent"
    );
    assert_eq!(thread.sent_at(), sent_at);
    let read = store
        .read(thread.id())
        .expect("conversation should read back");
    assert_eq!(read.sent_at(), sent_at);
}

#[tokio::test]
async fn rewind_drops_later_turns_and_restores_files() {
    let (folder, assistant) = project();
    let threads = tempfile::tempdir().expect("temp dir should be created");
    let scripted = Scripted::new();
    scripted
        .asks(
            &tool(WRITE),
            json!({ "path": "a.txt", "content": "changed\n" }),
        )
        .says("Rewrote it.");

    let store = Store::new(threads.path());
    let mut watched = Watched::new(assistant);
    watched.desk.keep_in(store.clone());
    let replies = watched
        .desk
        .ask(connected_model(&scripted), "change a.txt")
        .expect("agent should build");
    watched.drive(replies).await;

    let path = folder.path().join("a.txt");
    assert_eq!(
        std::fs::read_to_string(&path).expect("file should be readable"),
        "changed\n"
    );
    let history = store.history(watched.desk.thread().id());
    let turn = &watched.desk.thread().turns()[0];
    let (stamp, at) = (turn.stamp(), turn.at());
    let changed = history.changed_since(at).expect("history should read");
    assert_eq!(changed.len(), 1);
    assert!(changed[0].ends_with("a.txt"));

    assert!(watched.desk.thread_mut().rewind(stamp));
    let thread: &Thread = watched.desk.thread();
    assert!(thread.turns().is_empty());
    assert!(thread.title().is_empty());
    let rewound = history.rewind(at).expect("history should read");
    assert_eq!(rewound.restored.len(), 1);
    assert!(rewound.failed.is_empty());
    assert_eq!(
        std::fs::read_to_string(&path).expect("file should be readable"),
        "hello\n"
    );

    watched.desk.keep();
    let id = watched.desk.thread().id().to_owned();
    drop(watched);
    drop(store);
    let read = Store::new(threads.path())
        .read(&id)
        .expect("conversation should read back");
    assert!(read.turns().is_empty());
    assert!(
        Store::new(threads.path())
            .history(&id)
            .changed_since(0)
            .expect("history should read")
            .is_empty()
    );
}
