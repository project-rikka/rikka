use std::time::Duration;

use rikka_syntax::Language;
use rikka_test_property::{Property, Source};
use rikka_theme::Theme;
use rikka_types::{Key, Modifiers, Point, PointerButton, ScrollDelta, Size};
use rikka_ui::*;
use rikka_widgets::*;

use crate::common::Shown;

const VIEW: Size = Size::new(300.0, 160.0);
const WHOLE: Size = Size::new(300.0, 2400.0);
const FRAME: Duration = Duration::from_millis(16);
const SETTLED: Duration = Duration::from_secs(5);
const PASSES: usize = 3;

const PIECES: [&str; 14] = [
    "word ",
    "\n",
    "    ",
    "\t",
    "fn main() {\n",
    "}\n",
    "\"text\"",
    "// note\n",
    "日本語",
    "👩‍👧",
    "\u{5E9}\u{5DC}\u{5D5}\u{5DD}",
    "e\u{301}",
    "averylongwordthatneverends",
    "\r\n",
];

const TYPED: [Key; 14] = [
    Key::Enter,
    Key::Tab,
    Key::Space,
    Key::Backspace,
    Key::Delete,
    Key::Char('a'),
    Key::Char('('),
    Key::Char(')'),
    Key::Char('{'),
    Key::Char('"'),
    Key::Char('/'),
    Key::Char('z'),
    Key::Char('y'),
    Key::Char('é'),
];

const MOVED: [Key; 9] = [
    Key::ArrowUp,
    Key::ArrowDown,
    Key::ArrowLeft,
    Key::ArrowRight,
    Key::Home,
    Key::End,
    Key::PageUp,
    Key::PageDown,
    Key::Escape,
];

#[derive(Clone, Copy, Debug)]
enum Style {
    Editor {
        wrap: bool,
        code: bool,
        language: Option<&'static str>,
    },
    Line {
        secret: bool,
        most: usize,
    },
}

#[derive(State)]
struct Page {
    document: TextDocument,
    style: Style,
}

fn page_view(page: &Page) -> Element {
    match page.style {
        Style::Editor {
            wrap,
            code,
            language,
        } => text_editor(&page.document)
            .wrap(wrap)
            .code(code)
            .language(language.and_then(Language::named))
            .autofocus(true)
            .grow(1.0)
            .build(),
        Style::Line { secret, most } => text_field(&page.document)
            .secret(secret)
            .max_len(most)
            .autofocus(true)
            .fill_width()
            .build(),
    }
}

#[derive(Debug)]
enum Step {
    Key(Key, Modifiers),
    Press {
        at: Point,
        times: usize,
        shift: bool,
    },
    Drag {
        from: Point,
        to: Point,
    },
    Wheel(f32),
    Compose(String),
    Commit(String),
    Replace(String),
    Resize(Size),
    Frame,
}

fn point(source: &mut Source) -> Point {
    Point::new(source.float(-10.0..=320.0), source.float(-10.0..=180.0))
}

fn modifiers(source: &mut Source) -> Modifiers {
    Modifiers {
        shift: source.chance(0.3),
        control: source.chance(0.3),
        ..Modifiers::NONE
    }
}

fn step(source: &mut Source) -> Step {
    match source.below(16) {
        0..=4 => Step::Key(source.pick(&TYPED), modifiers(source)),
        5..=8 => Step::Key(source.pick(&MOVED), modifiers(source)),
        9 => Step::Press {
            at: point(source),
            times: source.int(1..=3),
            shift: source.bool(),
        },
        10 => Step::Drag {
            from: point(source),
            to: point(source),
        },
        11 => Step::Wheel(source.float(-6.0..=6.0)),
        12 => Step::Compose(source.text_of(&PIECES, 0..=1)),
        13 => Step::Commit(source.text_of(&PIECES, 0..=3)),
        14 => match source.bool() {
            true => Step::Replace(source.text_of(&PIECES, 0..=20)),
            false => Step::Resize(Size::new(
                source.float(1.0..=500.0),
                source.float(1.0..=300.0),
            )),
        },
        _ => Step::Frame,
    }
}

fn shown(document: TextDocument, style: Style, view: Size) -> Shown<Page> {
    let ui = TypedUi::new(Page { document, style }, page_view, Theme::dark());
    let mut shown = Shown::new(ui, view);
    settle(&mut shown);
    shown
}

fn settle(shown: &mut Shown<Page>) {
    for _ in 0..PASSES {
        shown.frame(SETTLED);
    }
}

fn take(shown: &mut Shown<Page>, step: Step) {
    match step {
        Step::Key(key, modifiers) => shown.key(key, modifiers),
        Step::Press { at, times, shift } => {
            let modifiers = Modifiers {
                shift,
                ..Modifiers::NONE
            };
            for _ in 0..times {
                shown.click(at, PointerButton::Primary, modifiers);
            }
        }
        Step::Drag { from, to } => shown.drag(from, to),
        Step::Wheel(notches) => {
            shown.wheel(Point::new(20.0, 20.0), ScrollDelta::from_up(notches));
        }
        Step::Compose(text) => {
            let cursor = Some(text.len()..text.len());
            shown.ui.handle_event(Event::Preedit { text, cursor });
        }
        Step::Commit(text) => {
            shown.ui.handle_event(Event::Commit(text));
        }
        Step::Replace(text) => shown.ui.state().document.set_text(&text),
        Step::Resize(view) => shown.ui.set_viewport(view, 1.0),
        Step::Frame => shown.frame(FRAME),
    }
}

fn lines(shown: &Shown<Page>) -> Vec<String> {
    shown
        .ui
        .dump()
        .lines()
        .map(str::trim_start)
        .filter(|line| starts_in_view(line))
        .map(|line| line.split(" clip ").next().unwrap_or(line).to_owned())
        .collect()
}

fn starts_in_view(line: &str) -> bool {
    line.strip_prefix("· text [")
        .and_then(|rect| rect.split(' ').nth(1))
        .and_then(|top| top.parse::<f32>().ok())
        .is_some_and(|top| top < WHOLE.height)
}

fn editor(source: &mut Source) -> Style {
    Style::Editor {
        wrap: source.bool(),
        code: source.bool(),
        language: source.pick(&[None, Some("rust"), Some("markdown")]),
    }
}

fn line(source: &mut Source) -> Style {
    Style::Line {
        secret: source.bool(),
        most: source.pick(&[0, 5, 1000]),
    }
}

#[test]
fn any_input_leaves_what_a_fresh_editor_shows() {
    check_against_a_fresh_one(editor);
}

#[test]
fn any_input_leaves_what_a_fresh_field_shows() {
    check_against_a_fresh_one(line);
}

fn check_against_a_fresh_one(style: fn(&mut Source) -> Style) {
    Property::new().cases(96).check(
        |source| {
            (
                style(source),
                source.text_of(&PIECES, 0..=40),
                source.vec(1..=24, step),
            )
        },
        |(style, text, steps)| {
            let document = TextDocument::new(text.as_str());
            let mut used = shown(document.clone(), style, VIEW);
            for step in steps {
                take(&mut used, step);
                let caret = document.caret();
                assert!(document.text().is_char_boundary(caret), "caret at {caret}");
            }
            used.ui.handle_event(Event::Preedit {
                text: String::new(),
                cursor: None,
            });
            used.key(Key::Escape, Modifiers::NONE);
            used.ui.set_viewport(WHOLE, 1.0);
            document.place_caret(0, false);
            document.reveal_caret();
            settle(&mut used);
            let fresh = shown(document, style, WHOLE);
            assert_eq!(lines(&used), lines(&fresh));
        },
    );
}
