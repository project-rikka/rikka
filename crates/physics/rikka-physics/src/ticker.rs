use rikka_physics_cloth::READBACK_LAG;

use crate::follow::{Follow, Pace, Step};

pub const MOST_TICKS: usize = READBACK_LAG as usize;
const TICK_EPSILON: f64 = 1.0e-3;

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Tick {
    pub clock: f64,
    pub time: f32,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Ticks {
    step: Step,
    ticks: [Tick; MOST_TICKS],
    len: usize,
}

impl Ticks {
    #[must_use]
    pub fn step(&self) -> Step {
        self.step
    }

    #[must_use]
    pub fn is_seek(&self) -> bool {
        self.step == Step::Seek
    }

    #[must_use]
    pub fn ticks(&self) -> &[Tick] {
        &self.ticks[..self.len]
    }
}

#[derive(Clone, Debug)]
pub struct Ticker {
    follow: Follow,
    interval: f64,
    followed: Option<f32>,
    posed: Option<f32>,
    accumulator: f64,
    clock: f64,
}

impl Ticker {
    #[must_use]
    pub fn new(rate: f32) -> Ticker {
        Ticker {
            follow: Follow::default(),
            interval: f64::from(rate).recip(),
            followed: None,
            posed: None,
            accumulator: 0.0,
            clock: 0.0,
        }
    }

    #[must_use]
    pub fn posed(&self) -> Option<f32> {
        self.posed
    }

    #[must_use]
    pub fn followed(&self) -> Option<f32> {
        self.followed
    }

    pub fn restart(&mut self) {
        self.followed = None;
        self.posed = None;
    }

    pub fn follow(&mut self, time: f32, pace: Pace) -> Ticks {
        let step = self.follow.step(self.followed, time, pace);
        let mut ticks = Ticks {
            step,
            ticks: [Tick::default(); MOST_TICKS],
            len: 0,
        };
        match step {
            Step::Seek => {
                self.accumulator = 0.0;
                self.clock = f64::from(time);
                ticks.ticks[0] = Tick {
                    clock: self.clock,
                    time,
                };
                ticks.len = 1;
            }
            Step::Advance(delta) => {
                let due = self.accumulate(delta);
                for (at, slot) in ticks.ticks[..due].iter_mut().enumerate() {
                    self.clock += self.interval;
                    let behind = self.accumulator + (due - 1 - at) as f64 * self.interval;
                    let posed = match pace {
                        Pace::Playing => time - behind.max(0.0) as f32,
                        Pace::Stopped { .. } => time,
                    };
                    *slot = Tick {
                        clock: self.clock,
                        time: posed,
                    };
                }
                ticks.len = due;
            }
        }
        if let Some(last) = ticks.ticks().last() {
            self.posed = Some(last.time);
        }
        self.followed = Some(time);
        ticks
    }

    fn accumulate(&mut self, delta: f32) -> usize {
        self.accumulator += f64::from(delta.max(0.0));
        let due = (self.accumulator / self.interval + TICK_EPSILON)
            .floor()
            .max(0.0);
        let steps = due.min(MOST_TICKS as f64) as usize;
        self.accumulator = match due > MOST_TICKS as f64 {
            true => 0.0,
            false => self.accumulator - steps as f64 * self.interval,
        };
        steps
    }
}
