use std::cell::Cell;
use std::rc::Rc;
use std::time::{Duration, Instant};

use rikka_renderer::Scene;
use rikka_theme::Theme;
use rikka_types::Size;
use rikka_ui::text::Blink;
use rikka_ui::{Element, Layout, Length, PaintCtx, Rendering, State, TypedUi, Widget};

const VIEW: Size = Size::new(40.0, 40.0);
const SHOWN_FOR: Duration = Duration::from_millis(200);
const HIDDEN_AT: Duration = Duration::from_millis(800);
const RESTING_AT: Duration = Duration::from_secs(11);

struct Caret {
    alpha: Rc<Cell<f32>>,
    moved: bool,
}

impl Widget for Caret {
    type State = Blink;

    fn layout(&self) -> Layout {
        Layout::row().size(Length::px(2.0), Length::px(16.0))
    }

    fn paint(&self, blink: &mut Blink, ctx: &mut PaintCtx<'_>) {
        if self.moved {
            blink.restart();
        }
        self.alpha.set(blink.alpha(ctx));
    }
}

#[derive(State)]
struct Field {
    alpha: Rc<Cell<f32>>,
    moved: bool,
}

fn view(field: &Field) -> Element {
    Element::new(Caret {
        alpha: Rc::clone(&field.alpha),
        moved: field.moved,
    })
}

struct Shown {
    ui: TypedUi<Field>,
    scene: Scene,
    alpha: Rc<Cell<f32>>,
}

impl Shown {
    fn new(now: Instant) -> Shown {
        let alpha = Rc::new(Cell::new(f32::NAN));
        let field = Field {
            alpha: Rc::clone(&alpha),
            moved: false,
        };
        let mut ui = TypedUi::new(field, view, Theme::dark());
        ui.set_viewport(VIEW, 1.0);
        let mut shown = Shown {
            ui,
            scene: Scene::new(),
            alpha,
        };
        shown.render(now);
        shown
    }

    fn render(&mut self, now: Instant) -> f32 {
        self.ui.request_frame();
        self.ui
            .render(Rendering::new(&mut self.scene).with_time(now));
        self.alpha.get()
    }

    fn move_caret(&mut self, moved: bool) {
        self.ui.update(|field| field.moved = moved);
    }
}

#[test]
fn caret_blinks_then_rests_shown() {
    let start = Instant::now();
    let mut caret = Shown::new(start);

    assert_eq!(caret.render(start + SHOWN_FOR), 1.0);
    assert!(
        caret.ui.next_wake().is_some(),
        "a shown caret waits for its fade"
    );
    assert_eq!(caret.render(start + HIDDEN_AT), 0.0);

    assert_eq!(caret.render(start + RESTING_AT), 1.0);
    assert!(
        caret.ui.next_wake().is_none(),
        "a resting caret asks for no wake"
    );
    assert!(
        !caret.ui.needs_render(),
        "a resting caret asks for no frame"
    );
}

#[test]
fn moved_caret_blinks_again() {
    let start = Instant::now();
    let mut caret = Shown::new(start);
    assert_eq!(caret.render(start + RESTING_AT), 1.0);

    caret.move_caret(true);
    caret.render(start + RESTING_AT);
    caret.move_caret(false);
    assert_eq!(caret.render(start + RESTING_AT + HIDDEN_AT), 0.0);
    assert!(caret.ui.next_wake().is_some(), "a moved caret blinks again");
}
