use crate::readback::{Movement, READBACK_LAG};

const SETTLED_SPEED: f32 = 0.005;
const SETTLED_STEPS: u32 = 30;

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(crate) struct Rest {
    still: u32,
    quiet: u32,
    asleep: bool,
}

impl Rest {
    pub(crate) fn observe(&mut self, still: bool, movement: Movement) {
        if !still {
            *self = Rest::default();
            return;
        }
        self.still = self.still.saturating_add(1);
        if self.asleep || self.still <= READBACK_LAG {
            return;
        }
        self.quiet = if movement.speed < SETTLED_SPEED {
            self.quiet + 1
        } else {
            0
        };
        self.asleep = self.quiet >= SETTLED_STEPS;
    }

    pub(crate) fn asleep(&self) -> bool {
        self.asleep
    }
}
