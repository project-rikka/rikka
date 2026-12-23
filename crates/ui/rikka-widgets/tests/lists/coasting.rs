use std::rc::Rc;
use std::time::{Duration, Instant};

use rikka_renderer::Scene;
use rikka_theme::Theme;
use rikka_types::{Gesture, GesturePhase, Modifiers, Point, PointerButton, ScrollDelta, Size};
use rikka_ui::*;
use rikka_widgets::*;

use super::drawn::{Drawn, DrawnRow};

const ROOM: Size = Size::new(400.0, 600.0);
const FRAME: Duration = Duration::from_millis(16);
const SETTLE_FRAMES: usize = 60;
const COAST_FRAMES: usize = 400;
const ROWS: usize = 2000;
const ROW: f32 = 50.0;
const STROKE: f32 = 40.0;
const STROKES: usize = 8;
const PIXEL: f32 = 1.0;

#[derive(State)]
struct Rows {
    drawn: Rc<Drawn<usize>>,
}

fn rows_view(rows: &Rows) -> Element {
    let drawn = Rc::clone(&rows.drawn);
    lazy_column(ROWS, move |slot| {
        Element::new(DrawnRow {
            name: slot.index,
            height: ROW,
            drawn: Rc::clone(&drawn),
        })
    })
    .estimate(Length::px(ROW))
    .fill()
    .build()
}

struct Pad {
    ui: TypedUi<Rows>,
    scene: Scene,
    now: Instant,
}

impl Pad {
    fn open() -> Pad {
        let rows = Rows {
            drawn: Rc::default(),
        };
        let mut ui = TypedUi::new(rows, rows_view, Theme::dark());
        ui.set_viewport(ROOM, 1.0);
        let mut pad = Pad {
            ui,
            scene: Scene::new(),
            now: Instant::now(),
        };
        pad.frames(SETTLE_FRAMES);
        pad
    }

    fn frame(&mut self) {
        self.now += FRAME;
        self.ui.request_frame();
        self.ui.render(
            Rendering::new(&mut self.scene)
                .with_time(self.now)
                .shown_at(self.now + FRAME),
        );
    }

    fn frames(&mut self, frames: usize) {
        for _ in 0..frames {
            self.frame();
        }
    }

    fn scroll(&mut self, by: f32, source: ScrollSource) {
        self.ui.handle_event(Event::Scroll {
            position: Point::new(ROOM.width / 2.0, ROOM.height / 2.0),
            delta: ScrollDelta::from_offset(Point::new(0.0, by)),
            modifiers: Modifiers::NONE,
            source,
        });
    }

    fn stroke(&mut self, by: f32, phase: ScrollPhase) {
        self.scroll(by, ScrollSource::Continuous(phase));
    }

    fn flick(&mut self) {
        self.stroke(STROKE, ScrollPhase::Began);
        self.frame();
        for _ in 1..STROKES {
            self.stroke(STROKE, ScrollPhase::Moved);
            self.frame();
        }
    }

    fn lift(&mut self) {
        self.stroke(0.0, ScrollPhase::Ended);
    }

    fn offset(&self) -> f32 {
        let rects = self.ui.state().drawn.rects();
        let (index, rect) = rects
            .iter()
            .filter(|(_, rect)| rect.y() > -ROW && rect.y() < ROOM.height)
            .min_by_key(|(index, _)| **index)
            .expect("a row in view");
        *index as f32 * ROW - rect.y()
    }

    fn coast(&mut self) -> Vec<f32> {
        let mut offsets = vec![self.offset()];
        for _ in 0..COAST_FRAMES {
            self.frame();
            offsets.push(self.offset());
        }
        offsets
    }
}

#[test]
fn touchpad_moves_the_content_exactly_with_the_fingers() {
    let mut pad = Pad::open();
    let mut travelled = 0.0;
    for (at, phase) in [
        ScrollPhase::Began,
        ScrollPhase::Moved,
        ScrollPhase::Moved,
        ScrollPhase::Moved,
    ]
    .into_iter()
    .enumerate()
    {
        let by = 13.0 + at as f32 * 7.0;
        pad.stroke(by, phase);
        pad.frame();
        travelled += by;
        assert_eq!(
            pad.offset(),
            travelled,
            "stroke {at} lagged behind the fingers"
        );
    }
    pad.stroke(-20.0, ScrollPhase::Moved);
    pad.frame();
    assert_eq!(
        pad.offset(),
        travelled - 20.0,
        "reversing lagged behind the fingers"
    );
}

#[test]
fn a_flick_coasts_on_and_slows_to_a_stop() {
    let mut pad = Pad::open();
    pad.flick();
    let lifted = pad.offset();
    assert_eq!(lifted, STROKE * STROKES as f32);
    pad.lift();
    let offsets = pad.coast();
    let steps: Vec<f32> = offsets.windows(2).map(|pair| pair[1] - pair[0]).collect();
    assert!(
        steps[1] > STROKE / 2.0,
        "the coast set off slower than the flick: {:?}",
        &steps[..4]
    );
    for (frame, pair) in steps.windows(2).enumerate() {
        assert!(pair[0] >= 0.0, "the coast turned back at frame {frame}");
        assert!(
            pair[1] <= pair[0] + PIXEL,
            "the coast sped up at frame {frame}: {} then {}",
            pair[0],
            pair[1]
        );
    }
    let rested = *offsets.last().expect("offsets");
    assert!(
        rested - lifted > STROKE * STROKES as f32 / 2.0,
        "coasted only {} past the lift",
        rested - lifted
    );
    assert!(
        steps[steps.len() - 20..].iter().all(|step| *step == 0.0),
        "still coasting after {COAST_FRAMES} frames"
    );
}

#[test]
fn a_press_or_resting_fingers_stop_the_coast() {
    let stops = [
        Event::PointerPressed {
            position: Point::new(ROOM.width / 2.0, ROOM.height / 2.0),
            button: PointerButton::Primary,
            modifiers: Modifiers::NONE,
        },
        Event::Gesture {
            position: Point::new(ROOM.width / 2.0, ROOM.height / 2.0),
            gesture: Gesture::Hold {
                phase: GesturePhase::Began,
                fingers: 2,
            },
        },
    ];
    for stop in stops {
        let mut pad = Pad::open();
        pad.flick();
        pad.lift();
        pad.frames(4);
        let coasting = pad.offset();
        pad.ui.handle_event(stop.clone());
        pad.frames(SETTLE_FRAMES);
        let stopped = pad.offset();
        assert!(
            (stopped - coasting).abs() <= STROKE * 2.0,
            "{stop:?} let the coast run from {coasting} to {stopped}"
        );
        pad.frames(SETTLE_FRAMES);
        assert_eq!(pad.offset(), stopped, "{stop:?} left the list drifting");
    }
}

#[test]
fn lifting_still_fingers_does_not_coast() {
    let mut pad = Pad::open();
    pad.flick();
    pad.frames(8);
    let rested = pad.offset();
    pad.lift();
    pad.frames(SETTLE_FRAMES);
    assert_eq!(pad.offset(), rested);
}

#[test]
fn a_wheel_notch_eases_to_its_step() {
    let mut pad = Pad::open();
    pad.scroll(120.0, ScrollSource::Wheel);
    pad.frame();
    let first = pad.offset();
    assert!(
        first > 0.0 && first < 120.0,
        "a wheel notch jumped to {first} in one frame"
    );
    pad.frames(SETTLE_FRAMES);
    assert_eq!(pad.offset(), 120.0);
}
