use std::time::{Duration, Instant};

use rikka_types::{Point, Rect};

const ZONE: f32 = 24.0;
const SPEED_PER_PIXEL: f32 = 14.0;
const FASTEST: f32 = 4000.0;
const LONGEST_STEP: Duration = Duration::from_millis(50);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EdgeAxes {
    Horizontal,
    Vertical,
    Both,
}

impl EdgeAxes {
    fn horizontal(self) -> bool {
        matches!(self, Self::Horizontal | Self::Both)
    }

    fn vertical(self) -> bool {
        matches!(self, Self::Vertical | Self::Both)
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct EdgeScroll {
    last: Option<Instant>,
}

impl EdgeScroll {
    pub fn step(
        &mut self,
        view: Rect,
        pointer: Point,
        axes: EdgeAxes,
        now: Instant,
    ) -> Option<Point> {
        let speed = Point::new(
            match axes.horizontal() {
                true => speed(pointer.x - view.min_x(), view.max_x() - pointer.x),
                false => 0.0,
            },
            match axes.vertical() {
                true => speed(pointer.y - view.min_y(), view.max_y() - pointer.y),
                false => 0.0,
            },
        );
        if speed == Point::ZERO {
            self.last = None;
            return None;
        }
        let elapsed = self
            .last
            .replace(now)
            .map_or(Duration::ZERO, |last| now.saturating_duration_since(last))
            .min(LONGEST_STEP)
            .as_secs_f32();
        Some(Point::new(speed.x * elapsed, speed.y * elapsed))
    }

    pub fn stop(&mut self) {
        self.last = None;
    }
}

fn speed(from_start: f32, from_end: f32) -> f32 {
    let pull = |inside: f32| ((ZONE - inside).max(0.0) * SPEED_PER_PIXEL).min(FASTEST);
    match from_start <= from_end {
        true => -pull(from_start),
        false => pull(from_end),
    }
}
