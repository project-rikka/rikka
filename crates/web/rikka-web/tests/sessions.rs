use rikka_engine_protocol::messages::{
    NavigationFinished, NavigationStarted, TabOpened, TabSaved, TabState, from_engine, to_engine,
    window_opened,
};
use rikka_web::{
    CloseReason, Disposition, Event, Popup, RuntimeEvent, SavedState, SessionSettings, WindowKey,
};

use crate::fake::FakeEngine;
use crate::support::{next, next_matching};

fn navigate(engine: &mut FakeEngine, navigation: i64, url: &str, error: i32) {
    engine.send(from_engine::Message::NavigationStarted(NavigationStarted {
        tab: 1,
        navigation,
        url: url.to_owned(),
        same_document: false,
    }));
    engine.change(
        1,
        TabState {
            url: url.to_owned(),
            loading: true,
            ..TabState::default()
        },
    );
    engine.send(from_engine::Message::NavigationFinished(
        NavigationFinished {
            tab: 1,
            navigation,
            url: url.to_owned(),
            committed: true,
            listed: error == 0,
            error,
            redirects: vec![url.to_owned()],
            ..NavigationFinished::default()
        },
    ));
    engine.change(
        1,
        TabState {
            url: url.to_owned(),
            ..TabState::default()
        },
    );
}

#[test]
fn orders_wait_for_the_engine_and_for_the_tab() {
    let (runtime, mut engine) = FakeEngine::start();
    let session = runtime
        .session(
            SessionSettings::new()
                .window(WindowKey::new(7))
                .private(true),
        )
        .expect("a session");
    session.load("https://first.test/");
    session.set_zoom(2.0);
    engine.send(from_engine::Message::Ready(
        rikka_engine_protocol::messages::Ready {},
    ));

    let asked = engine.asked_tab();
    assert_eq!(
        asked.window_key,
        WindowKey::new(7).number().map_or(0, |key| key + 2)
    );
    assert!(asked.incognito);
    assert!(
        asked.url.is_empty(),
        "the page loads once scripts are in place"
    );
    engine.open_tab(TabOpened {
        tab: 1,
        request: asked.request,
        ..TabOpened::default()
    });
    let first = engine.next(|message| match message {
        to_engine::Message::Navigate(navigate) => Some(navigate),
        to_engine::Message::SetZoom(_) => panic!("orders keep their order"),
        _ => None,
    });
    assert_eq!((first.tab, first.url.as_str()), (1, "https://first.test/"));
    let zoom = engine.next(|message| match message {
        to_engine::Message::SetZoom(zoom) => Some(zoom.factor),
        _ => None,
    });
    assert!((zoom - 2.0).abs() < f64::EPSILON);
}

#[test]
fn only_wanted_pages_are_reported() {
    let (runtime, mut engine) = FakeEngine::ready();
    let session = runtime.session(SessionSettings::new()).expect("a session");
    let mut events = session.events().expect("the first to ask takes the events");
    session.load("https://page.test/");
    engine.open(1);
    navigate(&mut engine, 1, "about:blank", 0);
    navigate(&mut engine, 2, "https://page.test/", 0);
    navigate(&mut engine, 3, "https://broken.test/", -105);

    let mut seen = Vec::new();
    while seen.len() < 5 {
        match next(&mut events) {
            Event::PageStarted(uri) => seen.push(format!("start {uri}")),
            Event::PageStopped { success } => seen.push(format!("stop {success}")),
            Event::Visit(visit) => seen.push(format!("visit {}", visit.uri)),
            _ => {}
        }
    }
    assert_eq!(
        seen,
        [
            "start https://page.test/",
            "visit https://page.test/",
            "stop true",
            "start https://broken.test/",
            "stop false",
        ]
    );
}

#[test]
fn saved_state_names_its_page_and_opens_a_tab_again() {
    let (runtime, mut engine) = FakeEngine::ready();
    let session = runtime.session(SessionSettings::new()).expect("a session");
    let mut events = session.events().expect("the first to ask takes the events");
    session.save();
    engine.open(1);
    navigate(&mut engine, 2, "https://page.test/", 0);
    engine.send(from_engine::Message::TabSaved(TabSaved {
        tab: 1,
        saved: b"history".to_vec(),
    }));
    let saved = next_matching(&mut events, |event| match event {
        Event::Saved(saved) => Some(saved),
        _ => None,
    });
    assert_eq!(
        (saved.uri(), saved.as_bytes()),
        ("https://page.test/", &b"history"[..])
    );

    let again = runtime.session(SessionSettings::new()).expect("a session");
    again.restore(&SavedState::new(saved.bytes()));
    assert_eq!(engine.asked_tab().saved, b"history");
}

#[test]
fn tabs_of_the_engine_say_where_they_belong() {
    let (runtime, mut engine) = FakeEngine::ready();
    let mut arrivals = runtime.events().expect("the first to ask takes the events");
    let session = runtime
        .session(SessionSettings::new().window(WindowKey::new(3)))
        .expect("a session");
    let mut events = session.events().expect("the first to ask takes the events");
    session.load("https://opener.test/");
    let key = engine.asked_tab();
    engine.window(10, window_opened::Kind::Normal, key.window_key);
    engine.window(11, window_opened::Kind::Popup, 0);
    engine.window(12, window_opened::Kind::Devtools, 0);
    engine.open_tab(TabOpened {
        tab: 1,
        window: 10,
        request: key.request,
        ..TabOpened::default()
    });

    let popup = Disposition::Popup(Popup {
        width: 400,
        height: 300,
    });
    for (tab, window, active, disposition) in [
        (2, 10, true, Disposition::Tab),
        (3, 10, false, Disposition::BackgroundTab),
        (4, 11, true, popup),
    ] {
        engine.open_tab(TabOpened {
            tab,
            window,
            active,
            opener: 1,
            ..TabOpened::default()
        });
        engine.change(
            tab,
            TabState {
                url: "https://opened.test/".to_owned(),
                ..TabState::default()
            },
        );
        let request = next_matching(&mut events, |event| match event {
            Event::NewSession(request) => Some(request),
            _ => None,
        });
        assert_eq!(
            (request.uri.as_str(), request.disposition),
            ("https://opened.test/", disposition)
        );
        request.deny();
        let closed = engine.next(|message| match message {
            to_engine::Message::CloseTab(close) => Some(close.tab),
            _ => None,
        });
        assert_eq!(closed, tab, "a refused tab closes");
    }

    engine.open_tab(TabOpened {
        tab: 5,
        window: 12,
        active: true,
        ..TabOpened::default()
    });
    engine.change(5, TabState::default());
    let unowned = next_matching(&mut arrivals, |event| match event {
        RuntimeEvent::Session(request) => Some(request),
        _ => None,
    });
    assert_eq!(
        (unowned.disposition, unowned.window),
        (Disposition::DevTools, None)
    );
}

#[test]
fn sessions_end_with_the_engine() {
    let (runtime, mut engine) = FakeEngine::ready();
    let session = runtime.session(SessionSettings::new()).expect("a session");
    let mut events = session.events().expect("the first to ask takes the events");
    session.load("https://page.test/");
    engine.open(1);
    drop(engine);
    let reason = next_matching(&mut events, |event| match event {
        Event::Closed(reason) => Some(reason),
        _ => None,
    });
    assert_eq!(reason, CloseReason::EngineExited);
    assert!(!session.is_open());
    assert!(runtime.session(SessionSettings::new()).is_err());
}
