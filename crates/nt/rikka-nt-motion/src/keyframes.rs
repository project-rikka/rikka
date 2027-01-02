//! Values that go from one keyframe to the next.

use crate::easing::Easing;
use crate::quantity::{Kind, Quantity};

#[derive(Clone, Copy, Debug, PartialEq)]
enum Goal {
    Value(Quantity),
    Formula(usize),
    Start,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Keyframe {
    time: f32,
    easing: Easing,
    goal: Goal,
}

impl Keyframe {
    fn read(kind: Kind, bytes: &[u8]) -> Option<Self> {
        const CONSTANT: u32 = 1;
        const FORMULA: u32 = 2;
        const GOAL: usize = 0x20;
        let (words, _) = bytes.as_chunks();
        let word = |index: usize| words.get(index).map(|word| u32::from_le_bytes(*word));
        let mut parameters = [0.0; 4];
        for (index, parameter) in (2..).zip(&mut parameters) {
            *parameter = f32::from_bits(word(index)?);
        }
        Some(Self {
            time: f32::from_bits(word(0)?),
            easing: Easing::read(word(1)?, parameters),
            goal: match word(6)? {
                CONSTANT if kind == Kind::Boolean => {
                    let number = f32::from_bits(word(8)?);
                    Goal::Value(Quantity::boolean(number != 0.0))
                }
                CONSTANT => Goal::Value(Quantity::read(kind, bytes.get(GOAL..)?)),
                FORMULA => Goal::Formula(word(8)? as usize),
                _ => Goal::Start,
            },
        })
    }

    /// Reads all keyframes of an animation of values of a kind.
    pub fn read_all(kind: Kind, bytes: &[u8]) -> Vec<Self> {
        const LEN: usize = 0x30;
        const LEAST_PAUSE: f32 = 0.001;
        let (chunks, _) = bytes.as_chunks::<LEN>();
        let mut all: Vec<Self> = chunks
            .iter()
            .filter_map(|bytes| Self::read(kind, bytes))
            .collect();
        for index in 1..all.len() {
            all[index].time = all[index].time.max(all[index - 1].time + LEAST_PAUSE);
        }
        all
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
enum Direction {
    #[default]
    Forward,
    Backward,
    ForwardFirst,
    BackwardFirst,
}

/// How often and how fast an animation runs.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Course {
    /// In seconds.
    pub delay: f32,
    /// Nothing for one that never ends.
    pub count: Option<f32>,
    direction: Direction,
    pub is_seen_early: bool,
}

impl Course {
    pub fn new(delay: f32, count: f32, direction: i64, is_seen_early: bool) -> Self {
        Self {
            delay,
            count: (count >= 0.0).then_some(count),
            direction: match direction {
                1 => Direction::Backward,
                2 => Direction::ForwardFirst,
                3 => Direction::BackwardFirst,
                _ => Direction::Forward,
            },
            is_seen_early,
        }
    }

    fn place(&self, time: f32, len: f32) -> (f32, bool) {
        let rounds = if len > 0.0 { time / len } else { f32::INFINITY };
        let is_over = self.count.is_some_and(|count| rounds >= count);
        let rounds = self.count.map_or(rounds, |count| rounds.min(count));
        let (round, share) = if !rounds.is_finite() {
            (0.0, 1.0)
        } else if is_over && rounds > 0.0 && rounds.fract() == 0.0 {
            (rounds - 1.0, 1.0)
        } else {
            (rounds.floor(), rounds.fract())
        };
        let is_odd = round.rem_euclid(2.0) >= 1.0;
        let is_backward = match self.direction {
            Direction::Forward => false,
            Direction::Backward => true,
            Direction::ForwardFirst => is_odd,
            Direction::BackwardFirst => !is_odd,
        };
        let share = if is_backward { 1.0 - share } else { share };
        (share * len, is_over)
    }
}

/// What an animation is at some time.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Stand {
    /// Not begun yet, so that the value is as before.
    Waiting,
    Running(Quantity),
    Over(Quantity),
}

impl Stand {
    pub fn value(self) -> Option<Quantity> {
        match self {
            Self::Waiting => None,
            Self::Running(value) | Self::Over(value) => Some(value),
        }
    }
}

/// The value so many seconds after the begin. `start` is what it was before,
/// and `solve` finds what a formula tells.
pub fn value(
    keyframes: &[Keyframe],
    course: &Course,
    time: f32,
    start: Quantity,
    mix_by_hue: bool,
    solve: impl FnMut(usize) -> Option<Quantity>,
) -> Option<Stand> {
    let time = time - course.delay;
    if time < 0.0 && !course.is_seen_early {
        return Some(Stand::Waiting);
    }
    let (place, is_over) = course.place(time.max(0.0), len(keyframes));
    let value = value_at(keyframes, place, start, mix_by_hue, solve)?;
    Some(if is_over {
        Stand::Over(value)
    } else {
        Stand::Running(value)
    })
}

/// The value at a place among the keyframes, in seconds from the first one.
pub fn value_at(
    keyframes: &[Keyframe],
    place: f32,
    start: Quantity,
    mix_by_hue: bool,
    mut solve: impl FnMut(usize) -> Option<Quantity>,
) -> Option<Quantity> {
    let next = keyframes.partition_point(|keyframe| keyframe.time <= place);
    let mut goal = |keyframe: &Keyframe| match keyframe.goal {
        Goal::Value(value) => Some(value),
        Goal::Formula(formula) => solve(formula),
        Goal::Start => Some(start),
    };
    let Some(to) = keyframes.get(next) else {
        return goal(keyframes.last()?);
    };
    let from = next.checked_sub(1).map(|index| &keyframes[index]);
    let from_time = from.map_or(0.0, |from| from.time);
    let from = match from {
        Some(from) => goal(from)?,
        None => start,
    };
    let share = (place - from_time) / (to.time - from_time);
    let share = to.easing.at(share.clamp(0.0, 1.0));
    let to = goal(to)?;
    Some(if mix_by_hue && from.kind() == Kind::Color {
        from.mixed_by_hue(&to, share)
    } else {
        from.mixed(&to, share)
    })
}

/// How long going through the keyframes once takes, in seconds.
pub fn len(keyframes: &[Keyframe]) -> f32 {
    keyframes.last().map_or(0.0, |last| last.time)
}

/// The value at the last keyframe, where the program told it.
pub fn end(keyframes: &[Keyframe]) -> Option<Quantity> {
    match keyframes.last()?.goal {
        Goal::Value(value) => Some(value),
        Goal::Formula(_) | Goal::Start => None,
    }
}
