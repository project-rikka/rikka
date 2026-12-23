use rikka_engine_protocol::messages::{Devtools, from_engine, to_engine};
use rikka_web::{DevtoolsEvent, SessionSettings};
use serde_json::{Value, json};

use crate::fake::FakeEngine;
use crate::support::{block_on, next};

fn say(engine: &mut FakeEngine, message: &Value) {
    engine.send(from_engine::Message::Devtools(Devtools {
        message: message.to_string(),
    }));
}

fn announce(engine: &mut FakeEngine, session: &str, method: &str, params: &Value) {
    say(
        engine,
        &json!({ "sessionId": session, "method": method, "params": params }),
    );
}

fn asked(engine: &mut FakeEngine, method: &str) -> Value {
    engine.next(|message| match message {
        to_engine::Message::Devtools(devtools) => {
            let call: Value = serde_json::from_str(&devtools.message).expect("a DevTools call");
            (call["method"] == method).then_some(call)
        }
        _ => None,
    })
}

#[test]
fn events_follow_a_page_and_its_frames_only() {
    let (runtime, mut engine) = FakeEngine::ready();
    let session = runtime.session(SessionSettings::new()).expect("a session");
    let inspected = session.clone();
    let attaching = std::thread::spawn(move || block_on(inspected.devtools()));
    engine.open(1);
    let attach = asked(&mut engine, "Target.attachToTarget");
    say(
        &mut engine,
        &json!({ "id": attach["id"], "result": { "sessionId": "page" } }),
    );
    let (devtools, mut events) = attaching
        .join()
        .expect("the attaching thread ends")
        .expect("the page is attached");
    assert_eq!(devtools.session(), "page");

    let frame = json!({ "sessionId": "frame" });
    announce(&mut engine, "other", "Page.loadEventFired", &json!({}));
    announce(&mut engine, "page", "Target.attachedToTarget", &frame);
    announce(
        &mut engine,
        "frame",
        "Page.frameNavigated",
        &json!({ "at": 1 }),
    );
    announce(&mut engine, "page", "Target.detachedFromTarget", &frame);
    announce(&mut engine, "frame", "Page.loadEventFired", &json!({}));
    announce(
        &mut engine,
        "page",
        "Page.loadEventFired",
        &json!({ "at": 2 }),
    );

    let event = |session: &str, method: &str, params: Value| DevtoolsEvent {
        session: session.to_owned(),
        method: method.to_owned(),
        params,
    };
    for expected in [
        event("page", "Target.attachedToTarget", frame.clone()),
        event("frame", "Page.frameNavigated", json!({ "at": 1 })),
        event("page", "Target.detachedFromTarget", frame),
        event("page", "Page.loadEventFired", json!({ "at": 2 })),
    ] {
        assert_eq!(next(&mut events), expected);
    }
}
