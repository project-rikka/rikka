use rikka_renderer::Scene;
use rikka_theme::Theme;
use rikka_types::{Modifiers, Point, PointerButton, Size};
use rikka_ui::*;
use rikka_widgets::{column, *};

const VIEW: Size = Size::new(400.0, 300.0);
const AT: Point = Point::new(20.0, 20.0);
const GAP: f32 = 4.0;
const FRUITS: [&str; 4] = ["Apple", "Banana", "Cherry", "Damson"];

#[derive(State)]
struct Shelf {
    chosen: Option<usize>,
}

fn shelf(_: &Shelf) -> impl View {
    column! {
        menu_button(text("Fruit"), || {
            FRUITS
                .iter()
                .enumerate()
                .map(|(row, fruit)| {
                    menu_item(*fruit).on_press(move |shelf: &mut Shelf| shelf.chosen = Some(row))
                })
                .collect()
        })
        .position(AT.x, AT.y);
    }
    .fill()
}

fn face() -> Point {
    Point::new(AT.x + 12.0, AT.y + ControlSize::default().height() / 2.0)
}

fn row(row: usize) -> Point {
    let top = AT.y + ControlSize::default().height() + GAP;
    let height = ControlSize::default().height() * 0.72;
    Point::new(AT.x + 40.0, top + 6.0 + height * (row as f32 + 0.5))
}

enum Step {
    Press(Point),
    Move(Point),
    Release(Point),
}

fn click(at: Point) -> [Step; 3] {
    [Step::Move(at), Step::Press(at), Step::Release(at)]
}

#[test]
fn menu_drops_below_its_button_and_chooses_on_release() {
    use Step::{Move, Press, Release};
    let held = vec![
        Press(face()),
        Move(Point::new(face().x + 2.0, face().y + 2.0)),
        Move(row(1)),
        Release(row(1)),
    ];
    let clicked = click(face()).into_iter().chain(click(row(2))).collect();
    let toggled = click(face())
        .into_iter()
        .chain(click(face()))
        .chain(click(row(0)))
        .collect();
    let cases: [(&str, Vec<Step>, Option<usize>); 3] = [
        ("held press dragged onto a row", held, Some(1)),
        ("click opens, click on a row chooses", clicked, Some(2)),
        ("second click on the button closes", toggled, None),
    ];
    for (case, steps, chosen) in cases {
        let mut scene = Scene::new();
        let mut ui = TypedUi::new(Shelf { chosen: None }, shelf, Theme::dark());
        ui.set_viewport(VIEW, 1.0);
        ui.render(&mut scene);
        for step in steps {
            let event = match step {
                Press(position) => Event::PointerPressed {
                    position,
                    button: PointerButton::Primary,
                    modifiers: Modifiers::NONE,
                },
                Move(to) => Event::PointerMoved(to),
                Release(position) => Event::PointerReleased {
                    position,
                    button: PointerButton::Primary,
                    modifiers: Modifiers::NONE,
                },
            };
            ui.handle_event(event);
            ui.render(&mut scene);
            ui.render(&mut scene);
        }
        assert_eq!(ui.state().chosen, chosen, "{case}");
    }
}
