use std::collections::VecDeque;
use std::time::{Duration, Instant};

const WINDOW: Duration = Duration::from_millis(100);

const STILL: Duration = Duration::from_millis(50);

const SHORTEST_SPAN: Duration = Duration::from_millis(4);

const COAST_FLOOR: f32 = 60.0;
const COAST_CEILING: f32 = 8000.0;

#[derive(Debug, Default)]
pub struct Velocity {
    samples: VecDeque<(Instant, f32)>,
}

impl Velocity {
    pub fn add(&mut self, at: Instant, position: f32) {
        self.samples.push_back((at, position));
        while let Some(&(oldest, _)) = self.samples.front()
            && at.saturating_duration_since(oldest) > WINDOW
        {
            self.samples.pop_front();
        }
    }

    pub fn shift(&mut self, by: f32) {
        for (_, position) in &mut self.samples {
            *position += by;
        }
    }

    pub fn clear(&mut self) {
        self.samples.clear();
    }

    #[must_use]
    pub fn at(&self, now: Instant) -> f32 {
        let (Some(&(first, from)), Some(&(last, to))) = (self.samples.front(), self.samples.back())
        else {
            return 0.0;
        };
        if now.saturating_duration_since(last) > STILL {
            return 0.0;
        }
        let span = last.saturating_duration_since(first);
        if span < SHORTEST_SPAN {
            return 0.0;
        }
        (to - from) / span.as_secs_f32()
    }

    /// The speed at which content coasts on when the fingers lift at `now`, or `None` when they
    /// had all but come to rest.
    #[must_use]
    pub fn coasting(&self, now: Instant) -> Option<f32> {
        let speed = self.at(now).clamp(-COAST_CEILING, COAST_CEILING);
        (speed.abs() >= COAST_FLOOR).then_some(speed)
    }
}
