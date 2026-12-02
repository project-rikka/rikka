use std::time::{Duration, Instant};

use rikka_renderer::Scene;
use rikka_theme::Theme;
use rikka_types::{Key, KeyCode, KeyLocation, Modifiers, Point, PointerButton, Size};
use rikka_ui::*;
use rikka_widgets::{column, *};

const VIEW: Size = Size::new(400.0, 220.0);
const SETTLED: Duration = Duration::from_secs(5);
const LIMIT: usize = 3;

const CONTROL: Modifiers = Modifiers {
    control: true,
    ..Modifiers::NONE
};

fn center() -> Point {
    Point::new(VIEW.width / 2.0, VIEW.height / 2.0)
}

#[derive(Clone, Copy)]
enum Kind {
    Button,
    Field,
    Secret,
    Limited,
}

#[derive(State)]
struct Probe {
    kind: Kind,
    pressed: usize,
    text: TextDocument,
}

impl Probe {
    fn pressed(&mut self) {
        self.pressed += 1;
    }

    fn edited(&mut self) {}

    fn control(&self) -> Element {
        match self.kind {
            Kind::Button => button("保存").on_press(Probe::pressed).build(),
            Kind::Field => text_field(&self.text)
                .placeholder("you@example.com")
                .on_change(Probe::edited)
                .on_submit(Probe::pressed)
                .build(),
            Kind::Secret => text_field(&self.text)
                .secret(true)
                .on_change(Probe::edited)
                .build(),
            Kind::Limited => text_field(&self.text)
                .max_len(LIMIT)
                .on_change(Probe::edited)
                .build(),
        }
    }
}

fn view(probe: &Probe) -> Element {
    column! { probe.control() }
        .align_items(Align::Center)
        .justify(Justify::Center)
        .padding(Space::ROOMY)
        .fill()
        .build()
}

fn probe(kind: Kind) -> (TypedUi<Probe>, Scene) {
    let mut scene = Scene::new();
    let state = Probe {
        kind,
        pressed: 0,
        text: TextDocument::new("あい"),
    };
    let mut ui = TypedUi::new(state, view, Theme::dark());
    ui.set_viewport(VIEW, 1.0);
    ui.render(&mut scene);
    (ui, scene)
}

fn click(ui: &mut TypedUi<Probe>, at: Point) {
    ui.handle_event(Event::PointerMoved(at));
    ui.handle_event(Event::PointerPressed {
        position: at,
        button: PointerButton::Primary,
        modifiers: Modifiers::NONE,
    });
    ui.handle_event(Event::PointerReleased {
        position: at,
        button: PointerButton::Primary,
        modifiers: Modifiers::NONE,
    });
}

fn settle(ui: &mut TypedUi<Probe>, scene: &mut Scene) {
    let now = Instant::now();
    ui.render(Rendering::new(scene).with_time(now));
    ui.render(Rendering::new(scene).with_time(now + SETTLED));
}

fn chord(ui: &mut TypedUi<Probe>, key: Key, modifiers: Modifiers) {
    ui.handle_event(Event::KeyPressed {
        key,
        code: KeyCode::UNKNOWN,
        location: KeyLocation::Standard,
        modifiers,
    });
}

fn press(ui: &mut TypedUi<Probe>, key: Key) {
    chord(ui, key, Modifiers::NONE);
}

#[test]
fn click_activates_button() {
    let (mut ui, mut scene) = probe(Kind::Button);
    click(&mut ui, center());
    assert_eq!(ui.state().pressed, 1);

    ui.render(&mut scene);
    click(&mut ui, Point::new(4.0, 4.0));
    assert_eq!(ui.state().pressed, 1);
}

#[test]
fn keys_edit_focused_field() {
    let (mut ui, mut scene) = probe(Kind::Field);
    click(&mut ui, center());
    ui.render(&mut scene);

    press(&mut ui, Key::Char('う'));
    assert_eq!(ui.state().text.text(), "あいう");

    press(&mut ui, Key::ArrowLeft);
    press(&mut ui, Key::Backspace);
    assert_eq!(ui.state().text.text(), "あう");

    press(&mut ui, Key::Home);
    press(&mut ui, Key::Delete);
    assert_eq!(ui.state().text.text(), "う");

    press(&mut ui, Key::Enter);
    assert_eq!(ui.state().pressed, 1);
}

#[test]
fn secret_field_hides_and_blocks_copy() {
    let (mut ui, mut scene) = probe(Kind::Secret);
    click(&mut ui, center());
    ui.render(&mut scene);

    chord(&mut ui, Key::Char('a'), CONTROL);
    chord(&mut ui, Key::Char('x'), CONTROL);
    assert_eq!(ui.state().text.text(), "あい", "secret text copied or cut");

    ui.handle_event(Event::Preedit {
        text: "か".to_owned(),
        cursor: None,
    });
    settle(&mut ui, &mut scene);
    assert!(
        ui.caret().is_none(),
        "secret field exposed caret to input method"
    );

    let debug = format!("{:?}", ui.state().text);
    assert!(!debug.contains('あ'), "secret text reported in plain");
}

#[test]
fn max_length_field_rejects_overflow() {
    let (mut ui, mut scene) = probe(Kind::Limited);
    click(&mut ui, center());
    ui.render(&mut scene);

    press(&mut ui, Key::Char('う'));
    assert_eq!(ui.state().text.text(), "あいう");

    press(&mut ui, Key::Char('え'));
    assert_eq!(
        ui.state().text.text(),
        "あいう",
        "field not limited to {LIMIT} characters"
    );

    chord(&mut ui, Key::Char('a'), CONTROL);
    ui.handle_event(Event::Commit("かきくけこ".to_owned()));
    assert_eq!(
        ui.state().text.text(),
        "かきく",
        "overflowing commit not truncated"
    );
}
