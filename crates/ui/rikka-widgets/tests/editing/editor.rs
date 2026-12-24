use std::time::{Duration, Instant};

use rikka_renderer::Scene;
use rikka_theme::Theme;
use rikka_types::{Key, KeyCode, KeyLocation, Modifiers, Point, ScrollDelta, Size};
use rikka_ui::*;
use rikka_widgets::*;

const VIEW: Size = Size::new(420.0, 200.0);
const SETTLED: Duration = Duration::from_secs(5);
const PASSES: usize = 3;
const CONTROL: Modifiers = Modifiers {
    control: true,
    ..Modifiers::NONE
};
const SHIFT_CONTROL: Modifiers = Modifiers {
    shift: true,
    control: true,
    ..Modifiers::NONE
};

#[derive(State)]
struct Pad {
    document: TextDocument,
    read_only: bool,
    wrap: bool,
    code: bool,
    language: Option<rikka_syntax::Language>,
    edits: usize,
    zoomed: i32,
}

fn document_of(text: &str) -> TextDocument {
    let document = TextDocument::new(text);
    document.place_caret(0, false);
    document
}

impl Pad {
    fn new(text: &str) -> Self {
        Self {
            document: document_of(text),
            read_only: false,
            wrap: false,
            code: false,
            language: None,
            edits: 0,
            zoomed: 0,
        }
    }

    fn code(text: &str, language: Option<&str>) -> Self {
        Self {
            code: true,
            language: language.and_then(rikka_syntax::Language::named),
            ..Self::new(text)
        }
    }
}

fn pad_view(pad: &Pad) -> Element {
    text_editor(&pad.document)
        .read_only(pad.read_only)
        .wrap(pad.wrap)
        .code(pad.code)
        .language(pad.language)
        .autofocus(true)
        .on_change(|pad: &mut Pad| pad.edits += 1)
        .on_zoom(|pad: &mut Pad, steps: i32| pad.zoomed += steps)
        .grow(1.0)
        .build()
}

struct Stage<S: State> {
    ui: TypedUi<S>,
    scene: Scene,
    clock: Instant,
}

impl<S: State> Stage<S> {
    fn new<V: View>(state: S, view: impl Fn(&S) -> V + 'static) -> Self {
        let mut stage = Self {
            ui: TypedUi::new(state, view, Theme::dark()),
            scene: Scene::new(),
            clock: Instant::now(),
        };
        stage.ui.set_viewport(VIEW, 1.0);
        stage.settle();
        stage
    }

    fn settle(&mut self) {
        for _ in 0..PASSES {
            self.clock += SETTLED;
            self.ui
                .render(Rendering::new(&mut self.scene).with_time(self.clock));
        }
    }

    fn state(&self) -> &S {
        self.ui.state()
    }
    fn press(&mut self, key: Key, modifiers: Modifiers) {
        self.press_within_frame(&[key], modifiers);
    }

    fn press_within_frame(&mut self, keys: &[Key], modifiers: Modifiers) {
        for &key in keys {
            self.ui.handle_event(Event::KeyPressed {
                key,
                code: KeyCode::UNKNOWN,
                location: KeyLocation::Standard,
                modifiers,
            });
        }
        self.settle();
    }

    fn type_text(&mut self, text: &str) {
        for character in text.chars() {
            let key = match character {
                ' ' => Key::Space,
                '\n' => Key::Enter,
                character => Key::Char(character),
            };
            self.press(key, Modifiers::NONE);
        }
    }
}

impl Stage<Pad> {
    fn pad(state: Pad) -> Self {
        Self::new(state, pad_view)
    }

    fn document(&self) -> TextDocument {
        self.state().document.clone()
    }
}

#[test]
fn typing_edits_document_once_per_key() {
    let mut harness = Stage::pad(Pad::new(""));
    harness.type_text("Hi あ");

    assert_eq!(harness.document().text(), "Hi あ");
    assert_eq!(harness.state().edits, 4, "expected one report per edit");
}

#[test]
fn control_wheel_zooms_instead_of_scrolling() {
    let text = (0..40).map(|line| line.to_string()).collect::<Vec<_>>();
    let mut harness = Stage::pad(Pad::new(&text.join("\n")));
    let wheel = |harness: &mut Stage<Pad>, modifiers: Modifiers| {
        harness.ui.handle_event(Event::Scroll {
            position: Point::new(VIEW.width / 2.0, VIEW.height / 2.0),
            delta: ScrollDelta::from_up(-2.0),
            modifiers,
            source: ScrollSource::Wheel,
        });
        harness.settle();
    };

    wheel(&mut harness, CONTROL);
    assert_eq!(harness.state().zoomed, -2);

    wheel(&mut harness, Modifiers::NONE);
    assert_eq!(harness.state().zoomed, -2);
}

#[test]
fn newline_keeps_indent_and_undoes_burst() {
    let mut harness = Stage::pad(Pad::new("    one"));
    harness.press(Key::End, Modifiers::NONE);
    harness.press(Key::Enter, Modifiers::NONE);
    harness.type_text("two");

    assert_eq!(harness.document().text(), "    one\n    two");

    harness.press(Key::Char('z'), CONTROL);
    assert_eq!(harness.document().text(), "    one\n    ");
    harness.press(Key::Char('z'), CONTROL);
    assert_eq!(harness.document().text(), "    one");
    harness.press(Key::Char('z'), SHIFT_CONTROL);
    assert_eq!(harness.document().text(), "    one\n    ");
}

#[test]
fn read_only_editor_moves_caret_only() {
    let mut harness = Stage::pad(Pad {
        read_only: true,
        ..Pad::new("one\ntwo")
    });
    harness.type_text("x");
    assert_eq!(harness.document().text(), "one\ntwo");

    harness.press(Key::ArrowDown, Modifiers::NONE);
    assert_eq!(harness.document().caret_line_column().0, 1);

    harness.press(Key::Char('a'), CONTROL);
    assert_eq!(harness.document().selected_text(), "one\ntwo");
}

#[test]
fn keys_within_one_frame_apply_in_order() {
    let mut harness = Stage::pad(Pad::new("one\ntwo\nthree"));
    harness.press_within_frame(
        &[
            Key::ArrowDown,
            Key::Char('x'),
            Key::Home,
            Key::ArrowDown,
            Key::Char('y'),
        ],
        Modifiers::NONE,
    );
    assert_eq!(harness.document().text(), "one\nxtwo\nythree");
}

#[test]
fn brackets_auto_close_and_skip() {
    let mut harness = Stage::pad(Pad::code("", None));
    harness.type_text("call(");
    assert_eq!(harness.document().text(), "call()");
    harness.type_text("x)");
    assert_eq!(harness.document().text(), "call(x)");
    assert_eq!(harness.document().caret(), 7);
}

#[test]
fn ctrl_slash_toggles_line_comment() {
    let mut harness = Stage::pad(Pad::code("let a = 1;", Some("rust")));
    harness.press(Key::Char('/'), CONTROL);
    assert_eq!(harness.document().text(), "// let a = 1;");
    harness.press(Key::Char('/'), CONTROL);
    assert_eq!(harness.document().text(), "let a = 1;");
}

#[test]
fn a_document_replaced_under_a_completion_closes_it() {
    let mut stage = Stage::pad(Pad::code("fn résumé() {}\n\n\n\n\n", Some("rust")));
    let document = stage.document();
    document.place_caret(document.len(), false);
    stage.type_text("r");
    document.set_text("日本語");
    stage.press(Key::ArrowUp, Modifiers::NONE);
    stage.press(Key::Tab, Modifiers::NONE);
    assert!(document.text().starts_with("日本語"));
}
