use std::time::Duration;

use rikka_mcp::protocol::{INVALID_PARAMS, NotificationFilter, Revision, Tool, method};
use rikka_mcp::{Failure, Notes, Notification};
use rikka_tool::{Advance, Progress};
use serde_json::{Value, json};

use crate::support::{Fixture, PATIENCE, client, serve};

async fn noted(notes: &mut Notes, named: &str) -> Notification {
    loop {
        let note = tokio::time::timeout(PATIENCE, notes.recv())
            .await
            .expect("a notification should arrive")
            .expect("the client should stay open");
        if note.method == named {
            return note;
        }
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn discovery_lists_and_calls_tools() {
    let (fixture, _) = Fixture::new();
    let (client, _notes) = client(serve(fixture));

    let greeting = client
        .negotiate(PATIENCE)
        .await
        .expect("the server should be discovered");
    assert_eq!(greeting.revision, Revision::LATEST);
    assert_eq!(greeting.instructions.as_deref(), Some("Say things back."));
    assert_eq!(
        greeting.server_info.map(|info| info.named().to_owned()),
        Some(String::from("Fixture"))
    );
    assert!(
        greeting
            .capabilities
            .tools
            .is_some_and(|tools| tools.announces_changes())
    );

    let tools: Vec<Tool> = client.list_all().await.expect("tools should be listed");
    let names: Vec<&str> = tools.iter().map(|tool| tool.name.as_str()).collect();
    assert_eq!(names, ["say", "wait"]);

    let said = client
        .call_tool("say", json!({ "text": "hello" }))
        .await
        .expect("the call should be answered")
        .into_reply()
        .expect("the call should succeed");
    assert_eq!(said.text(), "said hello");

    let unknown = client.call_tool("sing", Value::Null).await;
    assert!(
        matches!(&unknown, Err(Failure::Refused(error)) if error.code == INVALID_PARAMS),
        "{unknown:?}"
    );
    let listed = client.call_tool("say", json!(["hello"])).await;
    assert!(matches!(listed, Err(Failure::NotAnObject(_))), "{listed:?}");
}

#[tokio::test(flavor = "multi_thread")]
async fn abandoned_call_stops_in_server() {
    let (fixture, stopped) = Fixture::new();
    let (client, _notes) = client(serve(fixture));
    client
        .negotiate(PATIENCE)
        .await
        .expect("the server should be discovered");

    let gave_up = tokio::time::timeout(
        Duration::from_millis(100),
        client.call_tool("wait", Value::Null),
    )
    .await;
    assert!(gave_up.is_err(), "the call never finishes by itself");
    tokio::time::timeout(PATIENCE, stopped)
        .await
        .expect("the server should stop the call")
        .expect("the call should be dropped");
}

#[tokio::test(flavor = "multi_thread")]
async fn subscription_announces_tool_changes() {
    let (fixture, _) = Fixture::new();
    let (client, mut notes) = client(serve(fixture.clone()));
    client
        .negotiate(PATIENCE)
        .await
        .expect("the server should be discovered");

    client.follow(NotificationFilter {
        tools_list_changed: true,
        ..NotificationFilter::default()
    });
    let acknowledged = noted(&mut notes, method::SUBSCRIPTIONS_ACKNOWLEDGED).await;
    let params = acknowledged
        .params
        .expect("the acknowledgment should carry params");
    assert_eq!(params["notifications"]["toolsListChanged"], json!(true));
    let subscription = params["_meta"]["io.modelcontextprotocol/subscriptionId"].clone();
    assert!(!subscription.is_null());

    fixture.change();
    let changed = noted(&mut notes, method::TOOLS_LIST_CHANGED).await;
    assert_eq!(
        changed.params.unwrap_or(Value::Null)["_meta"]["io.modelcontextprotocol/subscriptionId"],
        subscription
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn a_followed_call_reports_its_progress() {
    let (fixture, _) = Fixture::new();
    let (client, _notes) = client(serve(fixture));
    client
        .negotiate(PATIENCE)
        .await
        .expect("the server should be discovered");

    let (sender, mut advances) = tokio::sync::mpsc::unbounded_channel();
    let progress = Progress::new(move |advance| {
        let _ = sender.send(advance);
    });
    client
        .call_tool_reporting("climb", Value::Null, progress)
        .await
        .expect("the call should be answered");
    assert_eq!(
        advances.recv().await,
        Some(Advance::new(1.0, 2.0).with_message("halfway"))
    );
}
