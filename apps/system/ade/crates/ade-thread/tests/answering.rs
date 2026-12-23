use std::sync::Arc;

use ade_thread::{Answer, Assistant, CallResult, Desk, Replies, Reply, Store, Thread};
use ade_tools::{ASK, BASH, Toolbox, facts};
use futures_util::StreamExt;
use rikka_agent::{CompactionPrompts, Notice};
use rikka_llm::{Effort, ModelInfo, Usage, json};
use rikka_llm_accounts::ConnectedModel;
use rikka_prompt::{Facts, Prompt};
use rikka_test_llm::Scripted;

use crate::support::connected_model;

const AGENT: &str = r#"+++
name = "Agent"

[limits]
most = 8

[params]
tasks = "The agents to start, at most {{most}} of them."
task = "What the agent is to do, and what it is to report."
label = "A short name for the agent."
job = "The agent job to carry on with, rather than starting one."
model = "The model to run it on, by name."
effort = "How hard it is to think."
+++

Starts agents of its own and returns their job ids.
"#;

const REVISED: &str = "Your instructions changed; these replace the earlier ones.";

fn project() -> (tempfile::TempDir, Assistant) {
    let folder = tempfile::tempdir().expect("temp dir should be created");
    std::fs::write(folder.path().join("a.txt"), "hello\n").expect("file should be written");
    let assistant = assistant_in(folder.path());
    (folder, assistant)
}

fn assistant_in(project: &std::path::Path) -> Assistant {
    instructed(project, "You are answering in a test.")
}

fn instructed(project: &std::path::Path, instruction: &str) -> Assistant {
    let toolbox = Toolbox::builder(project)
        .build()
        .expect("tools should be declared");

    Assistant::builder(toolbox)
        .instruction(instruction)
        .revision_heading(REVISED)
        .compaction_prompts(
            CompactionPrompts::new("Say what has happened so far.")
                .framing("What happened so far: {{summary}}"),
        )
        .subagents(
            vec!["You are an agent of a test.".to_owned()],
            &agent(),
            &tool_facts(),
        )
        .build()
        .expect("prompts and tools should load")
}

fn agent() -> Prompt {
    Prompt::read("agent", AGENT).expect("document should parse")
}

fn sized(window: u64) -> ModelInfo {
    serde_json::from_value(json!({
        "id": "scripted",
        "name": "Scripted",
        "context": window,
        "output": 1_000,
        "vision": false,
        "efforts": [],
    }))
    .expect("selection should have model info")
}

fn tool_facts() -> Facts {
    facts().expect("shipped documents should parse")
}

fn tool(stem: &str) -> String {
    match stem {
        "agent" => agent().name().to_owned(),
        stem => tool_facts()
            .get(&format!("{stem}_tool"))
            .expect("every tool should have a name")
            .to_owned(),
    }
}

fn equipped(assistant: Assistant) -> Desk {
    let mut desk = Desk::new(Thread::new());
    let _unequipped = desk.equip(assistant);
    desk
}

fn assistant(desk: &Desk) -> &Assistant {
    desk.assistant().expect("desk should be equipped")
}

async fn answered(desk: &mut Desk, hired: ConnectedModel, ask: &str) -> Vec<Reply> {
    let replies = desk.ask(hired, ask).expect("agent should build");
    applied(desk, replies).await
}

async fn applied(desk: &mut Desk, mut replies: Replies) -> Vec<Reply> {
    let mut seen = Vec::new();
    while let Some(reply) = replies.next().await {
        desk.apply(&reply);
        seen.push(reply);
    }
    seen
}

#[tokio::test]
async fn turn_reads_file_and_answers() {
    let (folder, assistant) = project();
    let scripted = Scripted::new();
    scripted
        .asks(&tool(BASH), json!({ "command": "cat a.txt" }))
        .says("It says hello.");

    let mut desk = equipped(assistant);
    let replies = answered(&mut desk, connected_model(&scripted), "what is in a.txt?").await;

    assert!(matches!(replies.last(), Some(Reply::Done)), "{replies:?}");
    let ran = replies
        .iter()
        .find_map(|reply| match reply {
            Reply::Finished { result, .. } => Some((result.output.clone(), result.failed)),
            _ => None,
        })
        .expect("tool should run");
    assert!(ran.0.contains("hello"), "{ran:?}");
    assert!(!ran.1);

    let mut answer = Answer::new("scripted");
    for reply in &replies {
        answer.apply(reply);
    }
    let (text, rounds) = answer.finish();

    assert_eq!(text.text(), "It says hello.");
    assert_eq!(rounds.len(), 1);
    assert_eq!(rounds[0].calls().len(), 1);
    assert_eq!(rounds[0].calls()[0].tool(), tool(BASH));

    drop(folder);
}

#[test]
fn finished_answer_keeps_the_live_round_numbers() {
    let mut answer = Answer::new("scripted");
    for reply in [
        Reply::Delta("looking".to_owned()),
        Reply::TurnFinished { context_tokens: 0 },
        Reply::Started {
            id: Arc::from("1"),
            tool: Arc::from(BASH),
            input: Arc::new(json!({ "command": "ls" })),
        },
        Reply::Finished {
            id: Arc::from("1"),
            result: CallResult::default(),
        },
        Reply::TurnFinished { context_tokens: 0 },
        Reply::Delta("done".to_owned()),
    ] {
        answer.apply(&reply);
    }

    let live: Vec<usize> = answer
        .rounds()
        .iter()
        .map(|round| round.calls().len())
        .collect();
    let (text, rounds) = answer.finish();
    let settled: Vec<usize> = rounds.iter().map(|round| round.calls().len()).collect();

    assert_eq!(text.text(), "done");
    assert_eq!(live, [settled, vec![0]].concat());
}

#[tokio::test]
async fn full_context_compacts_and_continues() {
    let (folder, assistant) = project();

    let scripted = Scripted::new();
    scripted.costing(Usage {
        input: 17_000,
        ..Usage::default()
    });
    scripted
        .asks(&tool(BASH), json!({ "command": "cat a.txt" }))
        .says("They asked what is in a.txt and it says hello.")
        .says("It says hello.");

    let replies = answered(
        &mut equipped(assistant),
        ConnectedModel::new(scripted.model(), Some(sized(30_000)), Effort::default()),
        "what is in a.txt?",
    )
    .await;

    assert!(matches!(replies.last(), Some(Reply::Done)), "{replies:?}");
    let folding = replies
        .iter()
        .position(|reply| matches!(reply, Reply::Compacting))
        .expect("compaction should be announced");
    let (folded, summary) = replies
        .iter()
        .enumerate()
        .find_map(|(at, reply)| match reply {
            Reply::Compacted(lead) => Some((at, lead.clone())),
            _ => None,
        })
        .expect("full context should compact");
    assert!(folding < folded);
    assert!(summary.contains("it says hello"), "{summary}");

    let requests = scripted.requests();
    assert_eq!(requests.len(), 3, "{requests:#?}");

    let summarising = requests[1].messages();
    assert_eq!(
        summarising.len(),
        3,
        "the fold shares what the turn had sent"
    );
    assert_eq!(requests[1].tools(), requests[0].tools());
    assert!(summarising[0].text().contains("what is in a.txt?"));
    assert!(
        summarising[2]
            .text()
            .contains("Say what has happened so far.")
    );

    let carried = requests[2].messages();
    assert_eq!(carried.len(), 1, "{carried:#?}");
    assert_eq!(
        carried[0].text(),
        summary,
        "the thread keeps the very lead the model carried on from"
    );
    assert!(
        !summary.trim_end().ends_with("it says hello."),
        "an automatic fold tells the model to carry on: {summary}"
    );

    drop(folder);
}

#[tokio::test]
async fn subagent_report_reaches_parent() {
    let (folder, assistant) = project();
    let scripted = Scripted::new();
    scripted
        .asks(
            &tool("agent"),
            json!({ "tasks": [{ "label": "a.txt", "task": "Say what a.txt holds." }] }),
        )
        .says("a.txt holds hello.")
        .says("a.txt holds hello.")
        .says("a.txt holds hello.");

    let mut desk = equipped(assistant);
    let replies = answered(&mut desk, connected_model(&scripted), "what is in a.txt?").await;
    let assistant = self::assistant(&desk);

    assert!(matches!(replies.last(), Some(Reply::Done)), "{replies:?}");
    let started = replies
        .iter()
        .find_map(|reply| match reply {
            Reply::Finished { result, .. } => Some((result.output.clone(), result.failed)),
            _ => None,
        })
        .expect("agent should start");
    assert!(!started.1, "{started:?}");
    assert!(started.0.contains("label=\"a.txt\""), "{started:?}");
    assert!(started.0.contains("job=\"1\""), "{started:?}");
    assert!(!started.0.contains("holds hello"), "{started:?}");

    let mut replies_seen: Vec<String> = replies
        .iter()
        .filter_map(|reply| match reply {
            Reply::Noticed(notice) => Some(notice.clone()),
            _ => None,
        })
        .collect();
    if replies_seen.is_empty() {
        replies_seen = assistant
            .notices()
            .wait()
            .await
            .iter()
            .map(|notice| notice.text().to_owned())
            .collect();
    }
    assert_eq!(replies_seen.len(), 1, "{replies_seen:?}");
    assert!(
        replies_seen[0].contains("kind=\"agent\""),
        "{replies_seen:?}"
    );
    assert!(replies_seen[0].contains("reported"), "{replies_seen:?}");

    let job = assistant.jobs().snapshot();
    assert_eq!(job.len(), 1, "{job:?}");
    assert_eq!(job[0].state(), &ade_thread::State::Reported);

    let requests = scripted.requests();
    assert!(
        requests[0].tools().contains(&tool("agent")) && requests[0].tools().contains(&tool(ASK)),
        "{:?}",
        requests[0].tools()
    );
    assert!(
        requests[1..].iter().any(|request| {
            let declared = request.tools();
            !declared.contains(&tool("agent"))
                && !declared.contains(&tool(ASK))
                && declared.contains(&tool(BASH))
        }),
        "the agent it started works with neither an agent tool nor a person to ask"
    );

    drop(folder);
}

#[tokio::test]
async fn desk_is_idle_only_while_nothing_runs_or_waits() {
    let (folder, assistant) = project();
    let scripted = Scripted::new();
    scripted.says("Hello.");
    let mut desk = equipped(assistant);
    assert!(desk.is_idle());

    let replies = desk
        .ask(connected_model(&scripted), "hi")
        .expect("agent should build");
    assert!(!desk.is_idle(), "an answering desk is busy");
    applied(&mut desk, replies).await;
    assert!(desk.is_idle());

    self::assistant(&desk)
        .notices()
        .post(Notice::new("a job ended").held());
    assert!(!desk.is_idle(), "a held notice waits for the next ask");

    drop(folder);
}

#[tokio::test]
async fn resumed_agent_carries_its_kept_conversation() {
    let (folder, assistant) = project();
    let kept = tempfile::tempdir().expect("temp dir should be created");
    let mut desk = Desk::new(Thread::new());
    desk.keep_in(Store::new(kept.path()));
    let _unequipped = desk.equip(assistant);

    let first = Scripted::new();
    first
        .asks(
            &tool("agent"),
            json!({ "tasks": [{ "label": "a.txt", "task": "Say what a.txt holds." }] }),
        )
        .says("a.txt holds hello.")
        .says("a.txt holds hello.")
        .says("a.txt holds hello.");
    answered(&mut desk, connected_model(&first), "what is in a.txt?").await;
    let _reported = self::assistant(&desk).notices().wait().await;

    let again = Scripted::new();
    again
        .asks(
            &tool("agent"),
            json!({ "tasks": [{ "label": "a.txt", "job": 1, "task": "And what else?" }] }),
        )
        .says("Nothing else.")
        .says("Nothing else.")
        .says("Nothing else.");
    answered(&mut desk, connected_model(&again), "ask it again").await;
    let _reported = self::assistant(&desk).notices().wait().await;

    let agent_messages: Vec<Vec<serde_json::Value>> = first
        .requests()
        .into_iter()
        .chain(again.requests())
        .filter(|request| !request.tools().contains(&tool("agent")))
        .map(|request| {
            request.body()["messages"]
                .as_array()
                .cloned()
                .unwrap_or_default()
        })
        .collect();
    let [sent, resumed] = agent_messages.as_slice() else {
        panic!("the agent should ask once and once again: {agent_messages:#?}");
    };
    assert_eq!(
        resumed.get(..sent.len()),
        Some(sent.as_slice()),
        "the resumed agent replays exactly what it sent before"
    );
    let carried_on: Vec<String> = resumed[sent.len()..]
        .iter()
        .map(|message| message.to_string())
        .collect();
    let [report, more] = carried_on.as_slice() else {
        panic!("its report and the new task follow: {carried_on:#?}");
    };
    assert!(report.contains("a.txt holds hello."), "{report}");
    assert!(more.contains("And what else?"), "{more}");

    drop(folder);
}
