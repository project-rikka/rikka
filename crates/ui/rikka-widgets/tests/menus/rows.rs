use std::time::{Duration, Instant};

use rikka_renderer::Scene;
use rikka_theme::Theme;
use rikka_types::{Key, KeyCode, KeyLocation, Modifiers, Point, PointerButton, Size};
use rikka_ui::*;
use rikka_widgets::*;

const VIEW: Size = Size::new(480.0, 360.0);
const ROW: f32 = 40.0;
const FRAME: Duration = Duration::from_millis(16);
const FRAMES: usize = 20;
const FRUITS: [&str; 3] = ["Apple", "Banana", "Cherry"];
const WITH_MENU: usize = 2;

#[derive(State)]
struct Basket {
    chosen: Option<(usize, &'static str)>,
}

fn fruit_menu(row: usize) -> Vec<MenuItem> {
    ["Open", "Remove"]
        .into_iter()
        .map(|action| {
            menu_item(action)
                .on_press(move |basket: &mut Basket| basket.chosen = Some((row, action)))
        })
        .collect()
}

fn basket_view(_: &Basket) -> Element {
    list(FRUITS.iter().enumerate().map(|(row, fruit)| {
        let item = list_item(*fruit);
        match row < WITH_MENU {
            true => item.menu(move || fruit_menu(row)),
            false => item,
        }
    }))
    .uniform(Length::px(ROW))
    .fill()
    .build()
}

struct Shelf {
    ui: TypedUi<Basket>,
    scene: Scene,
    now: Instant,
}

impl Shelf {
    fn new() -> Shelf {
        let mut ui = TypedUi::new(Basket { chosen: None }, basket_view, Theme::dark());
        ui.set_viewport(VIEW, 1.0);
        let mut shelf = Shelf {
            ui,
            scene: Scene::new(),
            now: Instant::now(),
        };
        shelf.settle();
        shelf
    }

    fn settle(&mut self) {
        for _ in 0..FRAMES {
            self.now += FRAME;
            self.ui
                .render(Rendering::new(&mut self.scene).with_time(self.now));
        }
    }

    fn right_click(&mut self, row: usize) {
        let position = Point::new(100.0, ROW * row as f32 + ROW / 4.0);
        let button = PointerButton::Secondary;
        let modifiers = Modifiers::NONE;
        for event in [
            Event::PointerMoved(position),
            Event::PointerPressed {
                position,
                button,
                modifiers,
            },
            Event::PointerReleased {
                position,
                button,
                modifiers,
            },
        ] {
            self.ui.handle_event(event);
        }
        self.settle();
    }

    fn press(&mut self, key: Key) {
        self.ui.handle_event(Event::KeyPressed {
            key,
            code: KeyCode::UNKNOWN,
            location: KeyLocation::Standard,
            modifiers: Modifiers::NONE,
        });
        self.ui
            .render(Rendering::new(&mut self.scene).with_time(self.now));
    }
}

#[test]
fn a_rows_menu_acts_on_that_row() {
    let cases: [(usize, Option<(usize, &str)>); 3] = [
        (0, Some((0, "Remove"))),
        (1, Some((1, "Remove"))),
        (2, None),
    ];
    for (row, expected) in cases {
        let mut shelf = Shelf::new();
        shelf.right_click(row);
        shelf.press(Key::ArrowDown);
        shelf.press(Key::ArrowDown);
        shelf.press(Key::Enter);
        assert_eq!(shelf.ui.state().chosen, expected, "row {row}");
    }
}
