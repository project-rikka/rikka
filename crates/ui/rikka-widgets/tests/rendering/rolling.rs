use std::cell::RefCell;
use std::rc::Rc;
use std::time::{Duration, Instant};

use rikka_renderer::Scene;
use rikka_test_property::{Property, Source};
use rikka_theme::Theme;
use rikka_types::Size;
use rikka_ui::*;
use rikka_widgets::*;

const PIECE_WIDTH: f32 = 10.0;
const FRAME: Duration = Duration::from_millis(16);
const SETTLE: Duration = Duration::from_millis(200);
const SETTLE_FRAMES: usize = 12;

#[derive(Default)]
struct Shown(RefCell<Vec<(f32, String)>>);

struct Piece {
    text: String,
    shown: Rc<Shown>,
}

impl Widget for Piece {
    type State = ();

    fn layout(&self) -> Layout {
        let width = PIECE_WIDTH * self.text.chars().count() as f32;
        Layout::row().size(Length::px(width), Length::px(20.0))
    }

    fn paint(&self, (): &mut (), ctx: &mut PaintCtx<'_>) {
        if !ctx.departing() {
            self.shown
                .0
                .borrow_mut()
                .push((ctx.bounds().x(), self.text.clone()));
        }
    }
}

#[derive(State)]
struct Reading {
    value: String,
    shown: Rc<Shown>,
}

fn reading_view(reading: &Reading) -> impl View {
    let shown = Rc::clone(&reading.shown);
    odometer(&reading.value, move |text| {
        Element::new(Piece {
            text,
            shown: Rc::clone(&shown),
        })
    })
}

fn value(source: &mut Source) -> String {
    let number = source.int(0..=120_000u32);
    match source.below(5) {
        0 => format!("{}:{:02}", number / 60 % 24, number % 60),
        1 => format!("{}%", number % 101),
        2 => format!("-{number}"),
        3 => format!("{}.{} °C", number / 10 % 50, number % 10),
        _ => number.to_string(),
    }
}

#[derive(Debug)]
struct Readings {
    values: Vec<(String, usize)>,
}

fn readings(source: &mut Source) -> Readings {
    Readings {
        values: source.vec(1..=8, |source| (value(source), source.int(0..=6usize))),
    }
}

#[test]
fn odometer_settles_on_the_last_value() {
    Property::new().cases(64).check(readings, |readings| {
        let shown = Rc::new(Shown::default());
        let reading = Reading {
            value: "0".to_owned(),
            shown: Rc::clone(&shown),
        };
        let mut ui = TypedUi::new(reading, reading_view, Theme::dark());
        ui.set_viewport(Size::new(400.0, 40.0), 1.0);
        let mut scene = Scene::new();
        let mut now = Instant::now();
        ui.render(Rendering::new(&mut scene).with_time(now));
        let mut last = String::new();
        for (value, frames) in readings.values {
            last.clone_from(&value);
            ui.update(|reading| reading.value = value);
            for _ in 0..=frames {
                now += FRAME;
                ui.request_frame();
                ui.render(Rendering::new(&mut scene).with_time(now));
            }
        }
        for _ in 0..SETTLE_FRAMES {
            now += SETTLE;
            ui.request_frame();
            ui.render(Rendering::new(&mut scene).with_time(now));
        }
        shown.0.borrow_mut().clear();
        ui.request_frame();
        ui.render(Rendering::new(&mut scene).with_time(now + SETTLE));
        let mut pieces = shown.0.borrow().clone();
        pieces.sort_by(|a, b| a.0.total_cmp(&b.0));
        let settled: String = pieces.into_iter().map(|(_, text)| text).collect();
        assert_eq!(settled, last, "settled reading");
    });
}
