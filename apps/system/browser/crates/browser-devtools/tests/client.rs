use std::sync::Arc;
use std::time::Duration;

use browser_devtools::{ActorId, Client, Error, Front, Transport};
use futures_channel::mpsc::{UnboundedReceiver, UnboundedSender, unbounded};
use futures_util::StreamExt;
use rikka_sync::Mutex;
use rikka_worker::block_on_timeout;
use serde_json::{Value, json};

const PATIENCE: Duration = Duration::from_secs(10);

#[derive(Clone, Default)]
struct Wire {
    sent: Arc<Mutex<Vec<Value>>>,
}

impl Transport for Wire {
    fn send(&self, packet: Value) {
        self.sent.lock().push(packet);
    }
}

struct Server {
    wire: Wire,
    replies: UnboundedSender<Value>,
}

impl Server {
    fn reply(&self, packet: Value) {
        self.replies
            .unbounded_send(packet)
            .expect("client reads packets");
    }

    fn sent(&self) -> Vec<Value> {
        self.wire.sent.lock().clone()
    }
}

fn connected() -> (
    Server,
    Client,
    UnboundedReceiver<browser_devtools::ActorEvent>,
) {
    let wire = Wire::default();
    let (replies, packets) = unbounded();
    replies
        .unbounded_send(json!({ "from": "root", "applicationType": "browser", "traits": {} }))
        .expect("greeting is queued");
    let (client, greeting, events) =
        block_on_timeout(Client::connect(wire.clone(), packets), PATIENCE)
            .expect("client connects in time")
            .expect("client connects");
    assert_eq!(greeting.application_type, "browser");
    (Server { wire, replies }, client, events)
}

fn wait<F: Future>(future: F) -> F::Output {
    block_on_timeout(future, PATIENCE).expect("reply arrives in time")
}

#[test]
fn replies_match_requests_per_actor_in_order() {
    let (server, client, _events) = connected();
    let walker = Front::new(&client, ActorId::from("walker1"));
    let style = Front::new(&client, ActorId::from("style1"));
    let first = walker.call::<Value>("children", json!({ "node": "a" }));
    let other = style.call::<Value>("getApplied", json!({}));
    let second = walker.call::<Value>("children", json!({ "node": "b" }));
    server.reply(json!({ "from": "style1", "entries": [] }));
    server.reply(json!({ "from": "walker1", "nodes": ["a"] }));
    server.reply(json!({ "from": "walker1", "nodes": ["b"] }));
    assert_eq!(wait(first).expect("first reply")["nodes"], json!(["a"]));
    assert_eq!(wait(second).expect("second reply")["nodes"], json!(["b"]));
    assert_eq!(wait(other).expect("other reply")["entries"], json!([]));
    let sent = server.sent();
    assert_eq!(
        sent[0],
        json!({ "to": "walker1", "type": "children", "node": "a" })
    );
    assert_eq!(sent[1]["to"], "style1");
}

#[test]
fn events_do_not_consume_pending_replies() {
    let (server, client, mut events) = connected();
    let thread = Front::new(&client, ActorId::from("thread1"));
    let resumed = thread.call::<Value>("resume", json!({}));
    server.reply(json!({ "from": "thread1", "type": "paused", "why": { "type": "breakpoint" } }));
    server.reply(json!({ "from": "thread1" }));
    assert!(wait(resumed).is_ok());
    let event = wait(events.next()).expect("event is delivered");
    assert_eq!(event.kind, "paused");
    assert_eq!(event.actor, ActorId::from("thread1"));
}

#[test]
fn refusals_become_errors() {
    let (server, client, _events) = connected();
    let node = Front::new(&client, ActorId::from("node9"));
    let reply = node.call::<Value>("getUniqueSelector", json!({}));
    server.reply(json!({ "from": "node9", "error": "noSuchActor", "message": "gone" }));
    let error = wait(reply).expect_err("refusal is an error");
    assert!(error.is_missing_actor());
}

#[test]
fn closing_fails_pending_requests() {
    let (server, client, _events) = connected();
    let walker = Front::new(&client, ActorId::from("walker1"));
    let reply = walker.call::<Value>("children", json!({}));
    drop(server);
    assert_eq!(wait(reply), Err(Error::Disconnected));
    assert!(client.is_closed());
}

#[test]
fn field_unwraps_named_reply() {
    let (server, client, _events) = connected();
    let console = Front::new(&client, ActorId::from("console1"));
    let reply = console.field::<String>("evaluateJSAsync", json!({ "text": "1" }), "resultID");
    server.reply(json!({ "from": "console1", "resultID": "1-2" }));
    assert_eq!(wait(reply).expect("result id"), "1-2");
}
