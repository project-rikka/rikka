use std::time::{Duration, Instant};

use rikka_renderer::Scene;
use rikka_theme::Theme;
use rikka_types::{Key, KeyCode, KeyLocation, Modifiers, Size};
use rikka_ui::*;
use rikka_widgets::*;

const VIEW: Size = Size::new(400.0, 600.0);
const ROW: f32 = 24.0;
const FRAME: Duration = Duration::from_millis(16);
const FRAMES: usize = 8;
const NAMES: [&str; 11] = [
    "apple.txt",
    "Banana",
    "blueberry",
    "Cherry",
    "Ｄａｔａ",
    "E\u{301}clair",
    "my music",
    "my pictures",
    "zz unreachable",
    "資料",
    "ΟΔΟΣ",
];
const UNREACHABLE: usize = 8;

type Stroke = (Key, Modifiers);

struct Case {
    name: &'static str,
    from: Option<usize>,
    strokes: &'static [Stroke],
    expected: Option<usize>,
}

const fn plain(letter: char) -> Stroke {
    (Key::Char(letter), Modifiers::NONE)
}

const fn case(
    name: &'static str,
    from: Option<usize>,
    strokes: &'static [Stroke],
    expected: Option<usize>,
) -> Case {
    Case {
        name,
        from,
        strokes,
        expected,
    }
}

#[derive(State)]
struct Picking {
    focus: Option<usize>,
    picks: Vec<Modifiers>,
}

fn picking_view(picking: &Picking) -> Element {
    lazy_column(NAMES.len(), |slot| {
        container(text(NAMES[slot.index]))
            .height(Length::px(ROW))
            .fill_width()
    })
    .uniform(ROW)
    .focus(picking.focus)
    .autofocus(true)
    .reachable(|index| index != UNREACHABLE)
    .typeahead(|index, typed| typed.matches(NAMES[index]))
    .on_focus(
        |picking: &mut Picking, index: usize, modifiers: Modifiers| {
            picking.focus = Some(index);
            picking.picks.push(modifiers);
        },
    )
    .fill()
    .build()
}

fn typed(from: Option<usize>, strokes: &[Stroke]) -> (Option<usize>, Vec<Modifiers>) {
    let picking = Picking {
        focus: from,
        picks: Vec::new(),
    };
    let mut ui = TypedUi::new(picking, picking_view, Theme::dark());
    ui.set_viewport(VIEW, 1.0);
    let mut scene = Scene::new();
    let mut now = Instant::now();
    let mut render = |ui: &mut TypedUi<Picking>| {
        now += FRAME;
        ui.request_frame();
        ui.render(Rendering::new(&mut scene).with_time(now));
    };
    for _ in 0..FRAMES {
        render(&mut ui);
    }
    for &(key, modifiers) in strokes {
        ui.handle_event(Event::KeyPressed {
            key,
            code: KeyCode::UNKNOWN,
            location: KeyLocation::Standard,
            modifiers,
        });
        render(&mut ui);
    }
    (ui.state().focus, ui.state().picks.clone())
}

#[test]
fn typing_selects_the_row_whose_name_starts_with_the_typed_letters() {
    const SPACE: Stroke = (Key::Space, Modifiers::NONE);
    const CASES: [Case; 15] = [
        case("first match", None, &[plain('b')], Some(1)),
        case(
            "same letter cycles",
            None,
            &[plain('b'), plain('b')],
            Some(2),
        ),
        case("cycle passes the focus", Some(1), &[plain('b')], Some(2)),
        case("cycle wraps", Some(2), &[plain('b')], Some(1)),
        case(
            "prefix keeps the focus",
            Some(3),
            &[plain('c'), plain('h')],
            Some(3),
        ),
        case(
            "prefix ignores case",
            None,
            &[(Key::Char('B'), Modifiers::SHIFT), plain('L')],
            Some(2),
        ),
        case(
            "compatibility width",
            None,
            &[plain('d'), plain('a')],
            Some(4),
        ),
        case("full-width key", None, &[plain('Ｃ')], Some(3)),
        case("decomposed name", None, &[plain('é')], Some(5)),
        case("non-Latin name", None, &[plain('資')], Some(9)),
        case(
            "space while typing",
            None,
            &[plain('m'), plain('y'), SPACE, plain('p')],
            Some(7),
        ),
        case(
            "final sigma",
            None,
            &[plain('ο'), plain('δ'), plain('ο'), plain('σ')],
            Some(10),
        ),
        case("unreachable rows", None, &[plain('z')], None),
        case("no match keeps the focus", Some(0), &[plain('q')], Some(0)),
        case(
            "chords are not typing",
            None,
            &[(Key::Char('a'), Modifiers::CONTROL)],
            None,
        ),
    ];
    for Case {
        name,
        from,
        strokes,
        expected,
    } in CASES
    {
        let (focus, picks) = typed(from, strokes);
        assert_eq!(focus, expected, "{name}");
        assert!(
            picks.iter().all(|modifiers| *modifiers == Modifiers::NONE),
            "{name}: typing must choose one row, never extend the selection"
        );
    }
}
