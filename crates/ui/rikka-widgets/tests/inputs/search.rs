use rikka_renderer::Scene;
use rikka_theme::Theme;
use rikka_types::{Key, KeyCode, KeyLocation, Modifiers, Point, PointerButton, Size};
use rikka_ui::*;
use rikka_widgets::{column, *};

const VIEW: Size = Size::new(400.0, 200.0);
const FIELD: f32 = 300.0;
const INSET: f32 = 12.0;
const LINE: f32 = INSET + 18.0;
const CLEAR: Point = Point::new(INSET + FIELD - INSET - 9.0, LINE);

#[derive(State)]
struct Finder {
    query: TextDocument,
    changes: usize,
    dismissed: bool,
}

fn finder(finder: &Finder) -> impl View {
    column! {
        popover(
            search_field(&finder.query)
                .on_change(|finder: &mut Finder| finder.changes += 1)
                .width(FIELD),
        )
        .on_dismiss(|finder: &mut Finder| finder.dismissed = true);
    }
    .fill()
}

#[derive(Clone, Copy, Debug)]
enum Step {
    Escape,
    ClearButton,
}

fn click(ui: &mut TypedUi<Finder>, scene: &mut Scene, at: Point) {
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
    ui.render(scene);
}

#[test]
fn escape_and_clear_button_empty_the_field_before_escape_leaves() {
    use Step::{ClearButton, Escape};
    let cases: [(&str, &[Step], usize, bool); 4] = [
        ("apple", &[Escape], 1, false),
        ("", &[Escape], 0, true),
        ("apple", &[Escape, Escape], 1, true),
        ("apple", &[ClearButton], 1, false),
    ];
    for (typed, steps, changes, dismissed) in cases {
        let mut scene = Scene::new();
        let state = Finder {
            query: TextDocument::new(typed),
            changes: 0,
            dismissed: false,
        };
        let mut ui = TypedUi::new(state, finder, Theme::dark());
        ui.set_viewport(VIEW, 1.0);
        ui.render(&mut scene);
        click(&mut ui, &mut scene, Point::new(INSET + FIELD / 3.0, LINE));
        let focused = ui.state().changes;
        for step in steps {
            match step {
                Escape => {
                    ui.handle_event(Event::KeyPressed {
                        key: Key::Escape,
                        code: KeyCode::UNKNOWN,
                        location: KeyLocation::Standard,
                        modifiers: Modifiers::NONE,
                    });
                    ui.render(&mut scene);
                }
                ClearButton => click(&mut ui, &mut scene, CLEAR),
            }
        }
        let case = format!("{typed:?} then {steps:?}");
        assert_eq!(ui.state().query.text(), "", "{case}");
        assert_eq!(ui.state().changes - focused, changes, "{case}");
        assert_eq!(ui.state().dismissed, dismissed, "{case}");
    }
}
