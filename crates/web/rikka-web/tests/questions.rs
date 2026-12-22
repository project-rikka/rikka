use futures_channel::mpsc::UnboundedReceiver;
use rikka_engine_protocol::messages::menu_request::Item;
use rikka_engine_protocol::messages::menu_request::item::{Kind, Role};
use rikka_engine_protocol::messages::permission_answer::Decision;
use rikka_engine_protocol::messages::{
    DialogRequest, MenuRequest, NavigationRequest, PermissionRequest, RequestWithdrawn, answer,
    dialog_request, from_engine, request,
};
use rikka_web::{EngineMenuItem, Event, MenuRole, Runtime, Session, SessionSettings};

use crate::fake::FakeEngine;
use crate::support::next_matching;

fn opened() -> (Runtime, FakeEngine, Session, UnboundedReceiver<Event>) {
    let (runtime, mut engine) = FakeEngine::ready();
    let session = runtime
        .session(SessionSettings::new().handle_load_requests(true))
        .expect("a session");
    let events = session.events().expect("the first to ask takes the events");
    session.load("https://page.test/");
    engine.open(1);
    (runtime, engine, session, events)
}

#[test]
fn a_dropped_question_is_declined() {
    let (_runtime, mut engine, _session, mut events) = opened();
    for (request, allowed) in [(5, true), (6, false)] {
        engine.ask(
            1,
            request,
            request::Content::Navigation(NavigationRequest {
                url: "https://next.test/".to_owned(),
                ..NavigationRequest::default()
            }),
        );
        let load = next_matching(&mut events, |event| match event {
            Event::LoadRequest(load) => Some(load),
            _ => None,
        });
        match allowed {
            true => load.allow(),
            false => drop(load),
        }
        let answer = engine.answer();
        assert_eq!(answer.request, request);
        assert_eq!(
            answer.content,
            allowed.then_some(answer::Content::Navigation(true))
        );
    }
}

#[test]
fn dialogs_and_permissions_carry_the_decision() {
    let (_runtime, mut engine, _session, mut events) = opened();
    engine.ask(
        1,
        1,
        request::Content::Dialog(DialogRequest {
            kind: dialog_request::Kind::Prompt.into(),
            message: "name?".to_owned(),
            ..DialogRequest::default()
        }),
    );
    let dialog = next_matching(&mut events, |event| match event {
        Event::Dialog(dialog) => Some(dialog),
        _ => None,
    });
    dialog.accept("六花");
    let Some(answer::Content::Dialog(typed)) = engine.answer().content else {
        panic!("a dialog's answer");
    };
    assert_eq!(typed.text, "六花");

    engine.ask(
        1,
        2,
        request::Content::Permission(PermissionRequest::default()),
    );
    let permission = next_matching(&mut events, |event| match event {
        Event::Permission(permission) => Some(permission),
        _ => None,
    });
    permission.allow_once();
    let Some(answer::Content::Permission(decided)) = engine.answer().content else {
        panic!("a permission's answer");
    };
    assert_eq!(decided.decision(), Decision::AllowOnce);
}

#[test]
fn menus_keep_the_commands_of_extensions() {
    let (_runtime, mut engine, _session, mut events) = opened();
    let inspect = Item {
        kind: Kind::Command.into(),
        command: 9,
        label: "Inspect".to_owned(),
        enabled: true,
        role: Role::Inspect.into(),
        ..Item::default()
    };
    let extra = Item {
        kind: Kind::Submenu.into(),
        label: "Extension".to_owned(),
        items: vec![Item {
            kind: Kind::Command.into(),
            command: 40,
            foreign: true,
            ..Item::default()
        }],
        ..Item::default()
    };
    engine.ask(
        1,
        1,
        request::Content::Menu(MenuRequest {
            view: 1,
            items: vec![inspect, extra],
            ..MenuRequest::default()
        }),
    );
    let menu = next_matching(&mut events, |event| match event {
        Event::ContextMenu(menu) => Some(menu),
        _ => None,
    });
    assert!(matches!(
        &menu.items[0],
        EngineMenuItem::Command {
            role: Some(MenuRole::Inspect),
            ..
        }
    ));
    assert!(menu.items[1].is_foreign() && !menu.items[0].is_foreign());
    let EngineMenuItem::Submenu { items, .. } = &menu.items[1] else {
        panic!("a submenu");
    };
    let EngineMenuItem::Command { command, .. } = items[0] else {
        panic!("a command");
    };
    menu.choose(command);
    let Some(answer::Content::Menu(chosen)) = engine.answer().content else {
        panic!("a menu's answer");
    };
    assert_eq!(chosen.command, 40);
}

#[test]
fn withdrawn_questions_are_named() {
    let (_runtime, mut engine, _session, mut events) = opened();
    engine.ask(1, 8, request::Content::Dialog(DialogRequest::default()));
    engine.send(from_engine::Message::RequestWithdrawn(RequestWithdrawn {
        request: 8,
        tab: 1,
    }));
    let dialog = next_matching(&mut events, |event| match event {
        Event::Dialog(dialog) => Some(dialog),
        _ => None,
    });
    let withdrawn = next_matching(&mut events, |event| match event {
        Event::RequestWithdrawn(id) => Some(id),
        _ => None,
    });
    assert_eq!(withdrawn, dialog.id());
}
