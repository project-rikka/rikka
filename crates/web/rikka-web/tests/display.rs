use std::os::fd::OwnedFd;
use std::time::Instant;

use rikka_gecko_protocol::display::{
    Button, EmbedderMessage, GeckoMessage, Modifiers as WireModifiers, ScrollSource, ViewId,
};
use rikka_gecko_protocol::surface;
use rikka_renderer::Scene;
use rikka_theme::Theme;
use rikka_types::{Key, KeyCode, KeyLocation, Modifiers, Point, PointerButton, ScrollDelta, Size};
use rikka_ui::{
    Element, Event as UiEvent, Rendering, ScrollSource as UiScroll, State, Styled, TypedUi,
};
use rikka_web::{Event, Session, SessionSettings, web_view};

use crate::fake::{FakeDisplay, FakeGecko};
use crate::support::next_matching;

const SCALE: f64 = 2.0;

struct Opened {
    _gecko: FakeGecko,
    display: FakeDisplay,
    session: Session,
    view: ViewId,
}

fn opened(settings: SessionSettings) -> (rikka_web::Runtime, Opened) {
    let (runtime, mut gecko) = FakeGecko::started();
    let session = runtime.session(settings).expect("a session opens");
    let open = gecko.opened_view();
    gecko.ready(&open.window);
    let display = gecko.display();
    display.create_view(open.view.id);
    let opened = Opened {
        _gecko: gecko,
        display,
        session,
        view: open.view.id,
    };
    (runtime, opened)
}

#[derive(State)]
struct Shown {
    session: Session,
}

fn shown(shown: &Shown) -> Element {
    Element::new(web_view(&shown.session).fill())
}

fn mounted(session: &Session) -> TypedUi<Shown> {
    let mut ui = TypedUi::new(
        Shown {
            session: session.clone(),
        },
        shown,
        Theme::dark(),
    );
    ui.set_viewport(Size::new(400.0, 300.0), SCALE as f32);
    ui.render(Rendering::new(&mut Scene::new()).with_time(Instant::now()));
    ui
}

fn memfd(bytes: &[u8]) -> OwnedFd {
    let memory =
        rustix::fs::memfd_create("fake-pixels", rustix::fs::MemfdFlags::CLOEXEC).expect("a memfd");
    rustix::io::write(&memory, bytes).expect("pixels are written");
    memory
}

#[test]
fn view_opens_at_requested_size() {
    let (runtime, mut gecko) = FakeGecko::started();
    let _session = runtime
        .session(SessionSettings::new().size(800, 600))
        .expect("a session opens");
    let open = gecko.opened_view();
    assert_eq!((open.view.width, open.view.height), (800, 600));
    assert_eq!(open.view.scale, 1.0);
    assert!(open.view.id > 0);
}

#[test]
fn created_view_receives_state_and_follows_visibility() {
    let (_runtime, opened) = opened(SessionSettings::new().size(640, 480));
    let view = opened.view;
    let geometry = opened.display.receive_until(|message| match message {
        EmbedderMessage::Geometry {
            view: target,
            width,
            height,
            scale,
        } if target == view => Some((width, height, scale)),
        _ => None,
    });
    assert_eq!(geometry, (640, 480, 1.0));
    opened.session.set_visible(false);
    let visible = opened.display.receive_until(|message| match message {
        EmbedderMessage::Visibility {
            view: target,
            visible,
        } if target == view && !visible => Some(visible),
        _ => None,
    });
    assert!(!visible);
}

#[test]
fn surface_offers_formats_and_releases_shared_memory() {
    let (_runtime, opened) = opened(SessionSettings::new());
    let surface = opened.display.surface(opened.view);
    let surface::EmbedderMessage::Formats { formats } = surface.receive() else {
        panic!("the surface first learns the host's formats");
    };
    assert!(
        formats.is_empty(),
        "a GPU-less host offers no dmabuf formats"
    );

    let (width, height) = (2, 2);
    surface.send(&surface::GeckoMessage::Shm {
        buffer: 7,
        width,
        height,
        stride: width * 4,
        memory: memfd(&[0x40; 16]),
    });
    surface.send(&surface::GeckoMessage::Present {
        buffer: 7,
        damage: Vec::new(),
        fence: None,
    });
    let surface::EmbedderMessage::Released { buffer } = surface.receive() else {
        panic!("shared memory is released once copied");
    };
    assert_eq!(buffer, 7);
}

#[test]
fn engine_requests_reach_session() {
    let (_runtime, opened) = opened(SessionSettings::new());
    let mut events = opened
        .session
        .events()
        .expect("the first to ask takes the events");
    opened.display.send(&GeckoMessage::FullscreenRequest {
        view: opened.view,
        fullscreen: true,
    });
    let fullscreen = next_matching(&mut events, |event| match event {
        Event::Fullscreen(fullscreen) => Some(fullscreen),
        _ => None,
    });
    assert!(fullscreen);
    assert!(opened.session.page().fullscreen);
    let confirmed = opened.display.receive_until(|message| match message {
        EmbedderMessage::Fullscreen { view, fullscreen } if view == opened.view => Some(fullscreen),
        _ => None,
    });
    assert!(confirmed);

    opened
        .display
        .send(&GeckoMessage::FocusRequest { view: opened.view });
    next_matching(&mut events, |event| match event {
        Event::FocusRequested => Some(()),
        _ => None,
    });
}

#[test]
fn widget_sizes_view_and_forwards_input() {
    let (_runtime, opened) = opened(SessionSettings::new());
    let view = opened.view;
    let mut ui = mounted(&opened.session);
    let geometry = opened.display.receive_until(|message| match message {
        EmbedderMessage::Geometry {
            view: target,
            width,
            height,
            scale,
        } if target == view && scale == SCALE => Some((width, height)),
        _ => None,
    });
    assert_eq!(geometry, (800, 600));

    let at = Point::new(30.0, 40.0);
    let modifiers = Modifiers {
        shift: true,
        control: true,
        ..Modifiers::NONE
    };
    ui.handle_event(UiEvent::PointerMoved(at));
    ui.handle_event(UiEvent::PointerPressed {
        position: at,
        button: PointerButton::Secondary,
        modifiers,
    });
    let button = opened.display.receive_until(|message| match message {
        EmbedderMessage::PointerButton {
            view: target,
            x,
            y,
            button,
            pressed,
            modifiers,
        } if target == view => Some((x, y, button, pressed, modifiers)),
        _ => None,
    });
    assert_eq!(
        button,
        (
            30.0,
            40.0,
            Button::Secondary,
            true,
            WireModifiers::SHIFT | WireModifiers::CONTROL
        )
    );

    ui.handle_event(UiEvent::Scroll {
        position: at,
        delta: ScrollDelta::from_up(1.0),
        modifiers: Modifiers::NONE,
        source: UiScroll::Wheel,
    });
    let scroll = opened.display.receive_until(|message| match message {
        EmbedderMessage::Scroll {
            view: target,
            dy,
            source,
            ..
        } if target == view => Some((dy, source)),
        _ => None,
    });
    assert_eq!(scroll, (-1.0, ScrollSource::Wheel), "one notch up");

    ui.handle_event(UiEvent::KeyPressed {
        key: Key::Char('a'),
        code: KeyCode::from_evdev(30),
        location: KeyLocation::Standard,
        modifiers: Modifiers::NONE,
    });
    let key = opened.display.receive_until(|message| match message {
        EmbedderMessage::Key {
            view: target,
            pressed,
            code,
            key,
            ..
        } if target == view => Some((pressed, code, key)),
        _ => None,
    });
    assert_eq!(key, (true, 38, "a".to_owned()));
}

#[test]
fn malformed_surface_is_dropped() {
    let (_runtime, opened) = opened(SessionSettings::new());
    let surface = opened.display.surface(opened.view);
    surface.receive();
    surface.send(&surface::GeckoMessage::Present {
        buffer: 99,
        damage: Vec::new(),
        fence: None,
    });
    assert!(
        surface.is_closed(),
        "presenting an unknown buffer ends the surface"
    );
}
