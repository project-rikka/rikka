use std::future::Future;
use std::task::{Context, Poll, Waker};

use rikka_engine_protocol::messages::{Evaluated, ScriptMessage, from_engine, to_engine};
use rikka_web::{
    Error, Event, InjectAt, MessageHandler, SessionSettings, UserContent, UserScript, World,
};
use serde_json::json;

use crate::fake::FakeEngine;
use crate::support::{block_on, next_matching};

#[test]
fn content_is_in_place_before_the_page_loads() {
    let (runtime, mut engine) = FakeEngine::ready();
    let session = runtime.session(SessionSettings::new()).expect("a session");
    session.load("https://page.test/");
    session.set_user_content(
        UserContent::new()
            .script(
                UserScript::new("probe", "probe()")
                    .world(World::isolated("ours"))
                    .inject_at(InjectAt::End),
            )
            .handler(MessageHandler::new("probe").world(World::isolated("ours"))),
    );
    engine.open(1);
    let given = engine.next(|message| match message {
        to_engine::Message::SetUserContent(given) => Some(given),
        to_engine::Message::Navigate(_) => panic!("the page loads without its scripts"),
        _ => None,
    });
    let content = given.content.expect("the content");
    assert_eq!(given.tab, 1);
    assert_eq!(content.scripts.len(), 1);
    assert!(content.scripts[0].at_end);
    assert_eq!(content.scripts[0].world, "ours");
    assert_eq!(content.handlers[0].name, "probe");
}

#[test]
fn pages_get_the_answer_to_their_message() {
    let (runtime, mut engine) = FakeEngine::ready();
    let session = runtime.session(SessionSettings::new()).expect("a session");
    let mut events = session.events().expect("the first to ask takes the events");
    session.load("https://page.test/");
    engine.open(1);
    engine.send(from_engine::Message::ScriptMessage(ScriptMessage {
        tab: 1,
        message: 9,
        handler: "probe".to_owned(),
        body: r#"{"n":2}"#.to_owned(),
        url: "https://frame.test/".to_owned(),
        top_frame: false,
    }));
    let message = next_matching(&mut events, |event| match event {
        Event::ScriptMessage(message) => Some(message),
        _ => None,
    });
    assert_eq!(message.body, json!({"n": 2}));
    assert_eq!(
        (message.frame_uri.as_str(), message.top_frame),
        ("https://frame.test/", false)
    );
    message
        .reply
        .expect("the page waits")
        .send(json!({"doubled": 4}));
    let answer = engine.next(|message| match message {
        to_engine::Message::AnswerScript(answer) => Some(answer),
        _ => None,
    });
    assert_eq!((answer.message, answer.failed), (9, false));
    assert_eq!(answer.answer, r#"{"doubled":4}"#);
}

#[test]
fn scripts_give_their_value_or_why_there_is_none() {
    let (runtime, mut engine) = FakeEngine::ready();
    let session = runtime.session(SessionSettings::new()).expect("a session");
    session.load("https://page.test/");
    engine.open(1);
    let mut settle = |failed: bool, result: &str| {
        let evaluated = session.evaluate("1 + 2", &World::Page);
        let mut evaluated = std::pin::pin!(evaluated);
        let asked = evaluated
            .as_mut()
            .poll(&mut Context::from_waker(Waker::noop()));
        assert!(matches!(asked, Poll::Pending));
        let request = engine.next(|message| match message {
            to_engine::Message::Evaluate(evaluate) => Some(evaluate.request),
            _ => None,
        });
        engine.send(from_engine::Message::Evaluated(Evaluated {
            request,
            failed,
            result: result.to_owned(),
        }));
        block_on(evaluated)
    };
    let refused = settle(true, "ReferenceError: x");
    assert!(matches!(refused, Err(Error::Rejected(reason)) if reason.contains("ReferenceError")));
    assert_eq!(settle(false, "3").expect("a value"), json!(3));
}

#[test]
fn a_closed_page_gives_no_value() {
    let (runtime, _engine) = FakeEngine::ready();
    let session = runtime.session(SessionSettings::new()).expect("a session");
    session.close();
    let evaluated = block_on(session.evaluate("1 + 2", &World::Page));
    assert!(matches!(evaluated, Err(Error::Closed)));
}
