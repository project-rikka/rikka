use rikka_renderer::Scene;
use rikka_theme::Theme;
use rikka_types::{Modifiers, Point, PointerButton, Size};
use rikka_ui::*;
use rikka_widgets::{column, row, *};

const VIEW: Size = Size::new(400.0, 220.0);
const BELOW: f32 = 120.0;

#[derive(State)]
struct Header {
    pressed: usize,
}

impl Header {
    fn pressed(&mut self) {
        self.pressed += 1;
    }
}

fn view(_: &Header) -> Element {
    let page = column! {
        row! {
            text("コメント 12,345 件").title().grow(1.0);
            segmented(0).segments(["Top", "Newest"]);
        }
        .align_items(Align::Center)
        .fill_width();
        button("Below")
            .on_press(Header::pressed)
            .fill_width()
            .height(Length::px(BELOW));
    }
    .width(Length::px(VIEW.width));
    scrollable(container(page).align_x(Align::Center).fill_width())
        .fill()
        .build()
}

#[test]
fn growing_title_beside_segmented_keeps_one_line() {
    let mut scene = Scene::new();
    let mut ui = TypedUi::new(Header { pressed: 0 }, view, Theme::dark());
    ui.set_viewport(VIEW, 1.0);
    ui.render(&mut scene);
    let at = Point::new(VIEW.width / 2.0, BELOW);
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
    assert_eq!(ui.state().pressed, 1);
}
