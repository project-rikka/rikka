const FRACTION_BITS: u32 = 32;
const UNIT: f64 = (1_u64 << FRACTION_BITS) as f64;
const FRACTION_SCALE: f32 = 1.0 / UNIT as f32;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Step(u64);

impl Step {
    pub(crate) const ONE: Step = Step(1 << FRACTION_BITS);

    pub(crate) fn from_ratio(ratio: f64) -> Step {
        Step(((ratio * UNIT + 0.5) as u64).max(1))
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) struct Position(u64);

impl Position {
    pub(crate) const ZERO: Position = Position(0);

    pub(crate) fn at_frame(frame: u64) -> Position {
        Position(frame.min(u64::from(u32::MAX)) << FRACTION_BITS)
    }

    pub(crate) fn frame(self) -> u64 {
        self.0 >> FRACTION_BITS
    }

    pub(crate) fn is_whole(self) -> bool {
        self.0 as u32 == 0
    }

    pub(crate) fn fraction(self) -> f32 {
        (self.0 as u32) as f32 * FRACTION_SCALE
    }

    pub(crate) fn advanced(self, step: Step) -> Position {
        Position(self.0 + step.0)
    }

    pub(crate) fn advanced_by(self, step: Step, times: usize) -> Position {
        Position(self.0 + step.0 * times as u64)
    }

    pub(crate) fn plus_frames(self, frames: usize) -> Position {
        Position(self.0 + ((frames as u64) << FRACTION_BITS))
    }

    pub(crate) fn minus_frames(self, frames: usize) -> Position {
        Position(self.0 - ((frames as u64) << FRACTION_BITS))
    }

    pub(crate) fn wrapped(self, length: Position) -> Position {
        Position(self.0 % length.0)
    }
}
