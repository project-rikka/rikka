use std::time::Instant;

use rikka_gecko_protocol::display::{
    Button, EmbedderMessage, Modifiers as WireModifiers, ScrollSource, ViewId,
};
use rikka_gecko_protocol::surface;
use rikka_renderer::Scene;
use rikka_theme::Theme;
use rikka_types::{Key, KeyCode, KeyLocation, Modifiers, Point, PointerButton, ScrollDelta, Size};
use rikka_ui::{
    Element, Event as UiEvent, Rendering, ScrollSource as UiScroll, State, Styled, TypedUi,
};
use rikka_web::{Session, SessionSettings, web_view};

use crate::fake::{FakeDisplay, FakeGecko};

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
