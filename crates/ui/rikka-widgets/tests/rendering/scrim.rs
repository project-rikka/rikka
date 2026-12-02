use rikka_renderer::Scene;
use rikka_theme::Theme;
use rikka_types::{Color, Modifiers, Point, PointerButton, Size};
use rikka_ui::*;
use rikka_widgets::*;

use crate::common::UNCOVERED;

const VIEW: u32 = 128;
const LIT: f32 = 64.0;
#[derive(State)]
struct Modal {
    open: bool,
}

fn modal_view(modal: &Modal) -> Element {
    let lit = container(column_of(Vec::<Element>::new()))
        .background(Color::WHITE)
        .width(Length::px(LIT))
        .height(Length::FILL)
        .build();
    let blurred = modal.open.then(|| {
        scrim()
            .on_dismiss(|modal: &mut Modal| modal.open = false)
            .build()
    });
    column_of(std::iter::once(lit).chain(blurred))
        .fill()
        .build()
}

fn modal() -> TypedUi<Modal> {
    let mut ui = TypedUi::new(Modal { open: true }, modal_view, Theme::dark());
    ui.set_background(Some(UNCOVERED));
    ui.set_viewport(Size::new(VIEW as f32, VIEW as f32), 1.0);
    ui
}

fn click(ui: &mut TypedUi<Modal>, at: Point) {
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

#[test]
fn scrim_press_dismisses() {
    let mut scene = Scene::new();
    let mut ui = modal();
    ui.render(&mut scene);

    click(&mut ui, Point::new(64.0, 64.0));
    ui.render(&mut scene);

    assert!(!ui.state().open);
}
