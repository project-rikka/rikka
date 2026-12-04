use std::time::Duration;

use ade_tools::BASH;
use rikka_llm::json;

use crate::support::Project;

#[tokio::test]
async fn command_runs_in_project_and_returns_output() {
    let project = Project::open();
    project.holds("here.txt", "");

    let reply = project
        .call(BASH, json!({ "command": "ls" }))
        .await
        .expect("call input should parse");
    assert_eq!(reply.text(), "here.txt");
    assert!(!reply.is_failed());
    assert!(project.logged().is_empty(), "a short answer leaves no log");

    let failed = project
        .call(BASH, json!({ "command": "echo oh no >&2; exit 3" }))
        .await
        .expect("call input should parse");
    assert!(failed.is_failed(), "{}", failed.text());
    assert!(failed.text().contains("code 3"), "{}", failed.text());
    assert!(failed.text().contains("oh no"), "{}", failed.text());

    assert!(project.call(BASH, json!({ "timeout": 10 })).await.is_err());
}

#[tokio::test]
async fn long_output_is_saved_to_log() {
    let project = Project::open();

    let reply = project
        .call(BASH, json!({ "command": "seq 1 20000" }))
        .await
        .expect("call input should parse");

    assert!(reply.text().starts_with("1\n2\n"), "{}", reply.text());
    assert!(reply.text().contains("truncated"), "{}", reply.text());
    assert!(reply.text().contains(".rikka/tmp/"), "{}", reply.text());
    assert!(project.only_log().ends_with("20000\n"));
}

#[tokio::test]
async fn dropped_call_kills_command() {
    let project = Project::open();
    let held = project.at("held");
    let made = std::process::Command::new("mkfifo")
        .arg(&held)
        .status()
        .expect("failed to run mkfifo");
    assert!(made.success());
    let command = format!("exec 3> {}; sleep 30", held.display());
    let reader = tokio::task::spawn_blocking(move || {
        let mut pipe = std::fs::File::open(held).expect("failed to open the fifo");
        std::io::Read::read_to_end(&mut pipe, &mut Vec::new())
    });

    let outcome = tokio::time::timeout(
        Duration::from_millis(200),
        project.call(BASH, json!({ "command": command })),
    )
    .await;

    assert!(
        outcome.is_err(),
        "the command ended before it was let go of"
    );
    tokio::time::timeout(Duration::from_secs(10), reader)
        .await
        .expect("the command carried on after the call ended")
        .expect("the reader panicked")
        .expect("failed to read the fifo");
    assert_eq!(project.toolbox().jobs().running(), 0);
}
