use std::rc::Rc;
use std::time::{Duration, Instant};

use rikka_renderer::Scene;
use rikka_theme::Theme;
use rikka_types::{Modifiers, Point, ScrollDelta, Size};
use rikka_ui::*;
use rikka_widgets::*;

const ROOM: Size = Size::new(400.0, 600.0);
const FRAME: Duration = Duration::from_millis(16);
const SETTLE_FRAMES: usize = 90;
const ROWS: u64 = 3000;
const INSERTED: u64 = 1_000_000;
const STILL: f32 = 0.5;

struct Row {
    height: f32,
}

impl Widget for Row {
    type State = ();

    fn layout(&self) -> Layout {
        Layout::row().size(Length::FILL, Length::px(self.height))
    }
}

fn height_of(name: u64) -> f32 {
    24.0 + (name * 37 % 90) as f32
}

#[derive(State)]
struct Rows {
    names: Tracked<Rc<[u64]>>,
    #[untracked]
    place: Place,
}

fn rows_view(rows: &Rows) -> Element {
    let names = Rc::clone(&rows.names);
    let named = Rc::clone(&rows.names);
    lazy_column(names.len(), move |slot| {
        Element::new(Row {
            height: height_of(names[slot.index]),
        })
    })
    .named(move |index| named[index])
    .estimate(Length::px(60.0))
    .place(&rows.place)
    .fill()
    .build()
}

struct Lane {
    ui: TypedUi<Rows>,
    scene: Scene,
    now: Instant,
}

impl Lane {
    fn open() -> Lane {
        let rows = Rows {
            names: Tracked::new((0..ROWS).collect::<Vec<u64>>().into()),
            place: Place::new(),
        };
        let mut ui = TypedUi::new(rows, rows_view, Theme::dark());
        ui.set_viewport(ROOM, 1.0);
        let mut lane = Lane {
            ui,
            scene: Scene::new(),
            now: Instant::now(),
        };
        lane.settle();
        lane
    }

    fn settle(&mut self) {
        for _ in 0..SETTLE_FRAMES {
            self.now += FRAME;
            self.ui
                .render(Rendering::new(&mut self.scene).with_time(self.now));
        }
    }

    fn scroll(&mut self, by: f32) {
        self.ui.handle_event(Event::Scroll {
            source: ScrollSource::Wheel,
            position: Point::new(ROOM.width / 2.0, ROOM.height / 2.0),
            delta: ScrollDelta::from_offset(Point::new(0.0, by)),
            modifiers: Modifiers::NONE,
        });
        self.settle();
    }

    fn standing(&self) -> (u64, f32) {
        let rows = self.ui.state();
        let (band, within) = rows
            .place
            .get()
            .row
            .expect("a measuring list publishes its row");
        (rows.names[band], within)
    }

    fn change(&mut self, change: impl FnOnce(&mut Vec<u64>)) {
        self.ui.update(|rows| {
            let mut names = rows.names.to_vec();
            change(&mut names);
            rows.names.set(names.into());
        });
        self.settle();
    }
}

#[test]
fn rows_added_above_and_below_leave_the_read_row_in_place() {
    let mut lane = Lane::open();
    for _ in 0..12 {
        lane.scroll(400.0);
    }
    let (name, within) = lane.standing();
    assert!(name > 20, "the reader scrolled past the inserted rows");

    lane.change(|names| {
        names.splice(5..5, INSERTED..INSERTED + 40);
        names.extend(INSERTED + 40..INSERTED + 400);
    });
    let (now, now_within) = lane.standing();
    assert_eq!(now, name);
    assert!(
        (now_within - within).abs() < STILL,
        "{within} moved to {now_within}"
    );

    lane.change(|names| {
        names.drain(2..30);
        names.truncate(names.len() - 200);
    });
    let (now, now_within) = lane.standing();
    assert_eq!(now, name);
    assert!(
        (now_within - within).abs() < STILL,
        "{within} moved to {now_within}"
    );
}

#[test]
fn appending_one_row_at_a_time_keeps_the_read_row_in_place() {
    let mut lane = Lane::open();
    for _ in 0..6 {
        lane.scroll(400.0);
    }
    let standing = lane.standing();
    for appended in 0..20 {
        lane.ui.update(|rows| {
            let mut names = rows.names.to_vec();
            names.push(INSERTED + appended);
            rows.names.set(names.into());
        });
        lane.now += FRAME;
        lane.ui
            .render(Rendering::new(&mut lane.scene).with_time(lane.now));
    }
    lane.settle();
    let (name, within) = lane.standing();
    assert_eq!(name, standing.0);
    assert!((within - standing.1).abs() < STILL);
    assert_eq!(lane.ui.state().names.len(), ROWS as usize + 20);
}
