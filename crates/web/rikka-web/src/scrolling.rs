use std::time::Instant;

use rikka_types::Point;
use rikka_ui::{Curve, Velocity, motion};

const SCROLL_STIFFNESS: f32 = critical_stiffness(motion::SCROLL);
const COAST_STIFFNESS: f32 = critical_stiffness(motion::COAST);

const fn critical_stiffness(curve: Curve) -> f32 {
    match curve {
        Curve::Spring(spring) if spring.damping_ratio == 1.0 => spring.stiffness,
        _ => panic!("the engine scrolls by critically damped springs only"),
    }
}

pub(crate) fn toolkit_scroll_feature() -> String {
    format!("ToolkitScroll:scroll_stiffness/{SCROLL_STIFFNESS}/coast_stiffness/{COAST_STIFFNESS}")
}

#[derive(Debug, Default)]
pub(crate) struct Stroke {
    travelled: Point,
    across: Velocity,
    down: Velocity,
}

impl Stroke {
    pub(crate) fn moved(&mut self, by: Point, now: Instant) {
        self.travelled += by;
        self.across.add(now, self.travelled.x);
        self.down.add(now, self.travelled.y);
    }

    pub(crate) fn lifted(&mut self, now: Instant) -> Point {
        let stroke = std::mem::take(self);
        let speed = |axis: Velocity| axis.coasting(now).unwrap_or_default();
        Point::new(speed(stroke.across), speed(stroke.down))
    }
}
