use rikka_renderer::Scene;
use rikka_theme::Theme;
use rikka_types::{Key, KeyCode, KeyLocation, Modifiers, Point, PointerButton, Size};
use rikka_ui::*;
use rikka_widgets::{column, *};

const VIEW: Size = Size::new(400.0, 300.0);
const TRIGGER: &str = "trigger";
const FRUITS: [&str; 5] = ["Apple", "Banana", "Blueberry", "Cherry", "Damson"];

#[derive(State)]
struct Picker {
    highlighted: Option<usize>,
    chosen: Option<(usize, Activation)>,
}

fn picking(picker: &Picker) -> impl View {
    let rows = FRUITS
        .iter()
        .enumerate()
        .map(|(row, fruit)| menu_item(*fruit).enabled(row != 4));
    column! {
        spacer().width(120.0).height(20.0).position(10.0, 10.0).build().keyed(TRIGGER);
        if picker.chosen.is_none() {
            menu()
                .items(rows)
                .highlighted(picker.highlighted)
                .on_choose(|picker: &mut Picker, row: usize, activation: Activation| {
                    picker.chosen = Some((row, activation));
                })
                .on_dismiss(|_: &mut Picker| {})
                .build()
                .anchored(Anchor::below(TRIGGER));
        }
    }
    .fill()
}

fn opened(highlighted: Option<usize>) -> (TypedUi<Picker>, Scene) {
    let mut scene = Scene::new();
    let picker = Picker {
        highlighted,
        chosen: None,
    };
    let mut ui = TypedUi::new(picker, picking, Theme::dark());
    ui.set_viewport(VIEW, 1.0);
    ui.render(&mut scene);
    ui.render(&mut scene);
    (ui, scene)
}

fn press(ui: &mut TypedUi<Picker>, scene: &mut Scene, key: Key) {
    ui.handle_event(Event::KeyPressed {
        key,
        code: KeyCode::UNKNOWN,
        location: KeyLocation::Standard,
        modifiers: Modifiers::NONE,
    });
    ui.render(scene);
}

#[derive(State)]
struct Board {
    open: Option<Point>,
    chosen: Option<usize>,
}

fn board(board: &Board) -> impl View {
    column! {
        context_request(spacer().fill(), |board: &mut Board, at: Point| {
            board.open = Some(at);
        })
        .fill();
        if let Some(at) = board.open {
            menu()
                .items(FRUITS.map(menu_item))
                .on_activate(|board: &mut Board, row: usize| {
                    board.chosen = Some(row);
                    board.open = None;
                })
                .on_dismiss(|board: &mut Board| board.open = None)
                .build()
                .anchored(Anchor::at(at));
        }
    }
    .fill()
}

enum Step {
    Press(Point, PointerButton),
    Move(Point),
    Release(Point, PointerButton),
}

fn row_at(opened: Point, leftward: bool, row: usize) -> Point {
    let row_height = ControlSize::default().height() * 0.72;
    let x = match leftward {
        true => opened.x - 40.0,
        false => opened.x + 40.0,
    };
    Point::new(x, opened.y + 6.0 + row_height * (row as f32 + 0.5))
}

fn play(steps: &[Step]) -> TypedUi<Board> {
    let mut scene = Scene::new();
    let mut ui = TypedUi::new(
        Board {
            open: None,
            chosen: None,
        },
        board,
        Theme::dark(),
    );
    ui.set_viewport(VIEW, 1.0);
    ui.render(&mut scene);
    for step in steps {
        let event = match *step {
            Step::Press(position, button) => Event::PointerPressed {
                position,
                button,
                modifiers: Modifiers::NONE,
            },
            Step::Move(to) => Event::PointerMoved(to),
            Step::Release(position, button) => Event::PointerReleased {
                position,
                button,
                modifiers: Modifiers::NONE,
            },
        };
        ui.handle_event(event);
        ui.render(&mut scene);
        ui.render(&mut scene);
    }
    ui
}

#[test]
fn pointer_chooses_on_release_where_it_lands() {
    use PointerButton::{Primary, Secondary};
    use Step::{Move, Press, Release};
    let at = Point::new(60.0, 40.0);
    let edge = Point::new(VIEW.width - 100.0, 40.0);
    let outside = Point::new(VIEW.width - 8.0, VIEW.height - 8.0);
    let cases: [(&str, Vec<Step>, Option<usize>, bool); 6] = [
        (
            "held right press dragged onto a row",
            vec![
                Press(at, Secondary),
                Move(Point::new(at.x + 2.0, at.y + 2.0)),
                Move(row_at(at, false, 1)),
                Release(row_at(at, false, 1), Secondary),
            ],
            Some(1),
            false,
        ),
        (
            "right click without travel keeps the menu",
            vec![Press(at, Secondary), Release(at, Secondary)],
            None,
            true,
        ),
        (
            "press on one row, release on another",
            vec![
                Press(at, Secondary),
                Release(at, Secondary),
                Move(row_at(at, false, 2)),
                Press(row_at(at, false, 2), Primary),
                Move(row_at(at, false, 3)),
                Release(row_at(at, false, 3), Primary),
            ],
            Some(3),
            false,
        ),
        (
            "release off the menu cancels",
            vec![
                Press(at, Secondary),
                Release(at, Secondary),
                Move(row_at(at, false, 1)),
                Press(row_at(at, false, 1), Primary),
                Move(outside),
                Release(outside, Primary),
            ],
            None,
            true,
        ),
        (
            "opens leftward where the right has no room",
            vec![
                Press(edge, Secondary),
                Release(edge, Secondary),
                Move(row_at(edge, true, 0)),
                Press(row_at(edge, true, 0), Primary),
                Release(row_at(edge, true, 0), Primary),
            ],
            Some(0),
            false,
        ),
        (
            "leaves the right of the pointer bare",
            vec![
                Press(edge, Secondary),
                Release(edge, Secondary),
                Move(row_at(edge, false, 0)),
                Press(row_at(edge, false, 0), Primary),
                Release(row_at(edge, false, 0), Primary),
            ],
            None,
            false,
        ),
    ];
    for (case, steps, chosen, open) in cases {
        let ui = play(&steps);
        assert_eq!(ui.state().chosen, chosen, "{case}");
        assert_eq!(ui.state().open.is_some(), open, "{case}");
    }
}

#[test]
fn keys_choose_rows_by_walk_and_typeahead() {
    let cases: [(Option<usize>, &[Key], usize); 8] = [
        (Some(3), &[], 3),
        (Some(1), &[Key::ArrowDown], 2),
        (Some(2), &[Key::Home], 0),
        (Some(0), &[Key::End], 3),
        (None, &[Key::Char('b')], 1),
        (None, &[Key::Char('b'), Key::Char('b')], 2),
        (None, &[Key::Char('B'), Key::Char('l')], 2),
        (Some(0), &[Key::Char('d'), Key::Char('c')], 0),
    ];
    for (highlighted, keys, expected) in cases {
        let (mut ui, mut scene) = opened(highlighted);
        for key in keys {
            press(&mut ui, &mut scene, *key);
        }
        press(&mut ui, &mut scene, Key::Enter);
        assert_eq!(
            ui.state().chosen,
            Some((expected, Activation::Keyboard)),
            "{highlighted:?} then {keys:?}"
        );
    }
}
