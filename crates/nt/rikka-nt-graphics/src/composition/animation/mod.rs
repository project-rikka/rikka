mod moment;

use std::sync::{Arc, Weak};

use rikka_nt_motion::keyframes::{self, Course, Keyframe, Stand};
use rikka_nt_motion::segments::{self, Segment};
use rikka_nt_motion::{Channels, Force, Formula, Kind, Orders, Playhead, Quantity, Reference};
use rikka_sync::RwLock;

use super::resources::{Node, Resource, binding, kind};

pub(super) use self::moment::Moment;

mod property {
    pub(super) const KIND: u32 = 0;
    pub(super) const DELAY: u32 = 15;
    pub(super) const COUNT: u32 = 16;
    pub(super) const DIRECTION: u32 = 17;
    pub(super) const STOP: u32 = 18;
    pub(super) const PLAYBACK: u32 = 19;
    pub(super) const DELAY_BEHAVIOR: u32 = 28;
    pub(super) const PROGRESS_BEHAVIOR: u32 = 33;
    pub(super) const COLOR_SPACE: u32 = 21;
    pub(super) const PROGRESS: u32 = 23;
    pub(super) const FORMULAS: u32 = 14;
    pub(super) const SOURCES: u32 = 13;
    pub(super) const REFERENCES: u32 = 14;
    pub(super) const FINAL_VALUE: u32 = 35;
    pub(super) const INITIAL_VALUE: u32 = 39;
    pub(super) const SPEED: u32 = 43;
    pub(super) const DAMPING: u32 = 47;
    pub(super) const PERIOD: u32 = 48;
    pub(super) const ACCELERATION: u32 = 49;
    pub(super) const RESTITUTION: u32 = 50;
}

#[derive(Clone, Debug, Default)]
pub(super) enum Program {
    #[default]
    None,
    Segments(Arc<[Segment]>),
    Keyframes(Arc<[Keyframe]>),
    Formula(Arc<Formula>, Arc<[Reference]>),
}

impl Program {
    pub(super) fn of(resource: &Resource) -> Self {
        match resource.kind {
            kind::ANIMATION => {
                let bytes = resource.shared_bytes(0, 1, 2).unwrap_or_default();
                Self::Segments(Segment::read_all(&bytes).into())
            }
            kind::KEYFRAMES => {
                let bytes = resource.shared_bytes(11, 12, 13).unwrap_or_default();
                let keyframes = kind_of(resource)
                    .map(|kind| Keyframe::read_all(kind, &bytes))
                    .unwrap_or_default();
                Self::Keyframes(keyframes.into())
            }
            kind::FORMULA => {
                let bytes = resource.shared_bytes(10, 11, 12).unwrap_or_default();
                let references = resource.bytes(property::REFERENCES).unwrap_or_default();
                Formula::read(&bytes).map_or(Self::None, |formula| {
                    Self::Formula(Arc::new(formula), Reference::read_all(references).into())
                })
            }
            _ => Self::None,
        }
    }
}

#[derive(Debug, Default)]
pub(super) struct Memory {
    playhead: Playhead,
    controller: Option<Weak<RwLock<Resource>>>,
    solved: Vec<Option<Quantity>>,
    last: Option<(i64, Quantity)>,
    is_over: bool,
    is_paused: bool,
    is_asked: bool,
}

pub(super) fn kind_of(animation: &Resource) -> Option<Kind> {
    animation
        .integer(property::KIND)
        .and_then(|kind| Kind::of(kind as u32))
}

pub(super) fn channels(animation: &Resource) -> Option<Channels> {
    animation.bytes(binding::CHANNELS).and_then(Channels::read)
}

pub(super) fn number(animation: &Resource, moment: &Moment) -> Option<f32> {
    const BEGIN: u32 = 4;
    let Program::Segments(segments) = &animation.program else {
        return None;
    };
    let begin = animation
        .bytes(BEGIN)
        .and_then(|ticks| ticks.first_chunk().copied())
        .map_or(animation.made, i64::from_le_bytes);
    let since = moment.now() - begin;
    let (value, goes_on) = segments::value_at(segments, since.max(0));
    if goes_on || since < 0 {
        moment.goes_on();
    }
    Some(value)
}

pub(super) fn animate(animation: &Node, parts: &mut [f32], moment: &Moment) {
    let animation = animation.read();
    let channels = channels(&animation);
    let whole = Quantity::new(Kind::of_len(parts.len()), parts);
    let start = channels.map_or(whole, |channels| channels.of(&whole));
    let start = kind_of(&animation).map_or(start, |kind| Quantity::new(kind, start.parts()));
    let Some(value) = value(&animation, start, moment) else {
        return;
    };
    match channels {
        Some(channels) => channels.put(&value, parts),
        None => {
            let len = parts.len().min(value.parts().len());
            parts[..len].copy_from_slice(&value.parts()[..len]);
        }
    }
}

fn value(animation: &Resource, start: Quantity, moment: &Moment) -> Option<Quantity> {
    {
        let mut memory = animation.memory.lock();
        let last = memory.last;
        if let Some((_, value)) = last.filter(|(at, _)| *at == moment.now() || memory.is_asked) {
            if !memory.is_over && !memory.is_paused {
                moment.goes_on_if_timed(animation);
            }
            return Some(value);
        }
        if memory.is_asked {
            return Some(start);
        }
        memory.is_asked = true;
    }
    let value = moment.deeper(|| found(animation, start, moment));
    let mut memory = animation.memory.lock();
    memory.is_asked = false;
    if let Some(value) = value {
        memory.last = Some((moment.now(), value));
    }
    value
}

impl Moment {
    fn goes_on_if_timed(&self, animation: &Resource) {
        if matches!(animation.kind, kind::KEYFRAMES | kind::FORCES) {
            self.goes_on();
        }
    }
}

fn found(animation: &Resource, start: Quantity, moment: &Moment) -> Option<Quantity> {
    match &animation.program {
        Program::Formula(formula, references) => formula.value(|place| {
            let reference = references.get(place)?;
            referred(animation, reference, start, moment)
        }),
        Program::Keyframes(keyframes) => by_keyframes(animation, keyframes, start, moment),
        _ if animation.kind == kind::FORCES => by_force(animation, start, moment),
        _ => None,
    }
}

fn referred(
    animation: &Resource,
    reference: &Reference,
    start: Quantity,
    moment: &Moment,
) -> Option<Quantity> {
    if reference.is_start {
        return Some(start);
    }
    let source = animation
        .references(property::SOURCES)
        .get(reference.source)?;
    source
        .read()
        .quantity(reference.property, reference.kind, moment)
}

pub(super) fn control(controller: &Node, animations: &[Node]) {
    for animation in animations {
        animation.read().memory.lock().controller = Some(Arc::downgrade(controller));
    }
}

fn orders_of(controller: &Resource, moment: &Moment) -> Orders {
    const PROGRESS: u32 = 2;
    const RATE: u32 = 3;
    let progress = controller
        .is_set(PROGRESS)
        .then(|| controller.number(PROGRESS, 0.0, moment).clamp(0.0, 1.0));
    Orders {
        progress,
        rate: controller.number(RATE, 1.0, moment),
    }
}

fn orders(animation: &Resource, moment: &Moment) -> Orders {
    let controller = animation.memory.lock().controller.clone();
    let controller = controller.and_then(|controller| controller.upgrade());
    let asked = controller
        .and_then(|controller| moment.deeper(|| Some(orders_of(&controller.read(), moment))));
    asked.unwrap_or(Orders::NONE)
}

fn by_keyframes(
    animation: &Resource,
    keyframes: &[Keyframe],
    start: Quantity,
    moment: &Moment,
) -> Option<Quantity> {
    const PLAYS: i64 = 1;
    const IS_PAUSED: i64 = 2;
    const BY_HUE: i64 = 1;
    const COUNTS_DELAY: i64 = 1;
    let integer = |property: u32| animation.integer(property);
    let is_playing = match integer(property::PLAYBACK) {
        Some(PLAYS) => true,
        Some(IS_PAUSED) => false,
        _ => {
            let last = animation.memory.lock().last;
            return last.map(|(_, value)| value);
        }
    };
    let plain = |property: u32, usual: f32| animation.plain_number(property).unwrap_or(usual);
    let course = Course::new(
        plain(property::DELAY, 0.0),
        plain(property::COUNT, 1.0),
        integer(property::DIRECTION).unwrap_or(0),
        integer(property::DELAY_BEHAVIOR) == Some(1),
    );
    let formulas = animation.references(property::FORMULAS);
    let solve = |place: usize| {
        let known = animation.memory.lock().solved.get(place).copied().flatten();
        known.or_else(|| {
            let formula = formulas.get(place)?.read();
            let solved = found(&formula, start, moment)?;
            let mut memory = animation.memory.lock();
            let len = memory.solved.len().max(place + 1);
            memory.solved.resize(len, None);
            memory.solved[place] = Some(solved);
            Some(solved)
        })
    };
    let mix_by_hue = integer(property::COLOR_SPACE) == Some(BY_HUE);
    if animation.properties.contains_key(&property::PROGRESS) {
        let progress = animation.number(property::PROGRESS, 0.0, moment);
        let place = progress.clamp(0.0, 1.0) * keyframes::len(keyframes);
        return keyframes::value_at(keyframes, place, start, mix_by_hue, solve);
    }
    let orders = orders(animation, moment);
    let whole = keyframes::len(keyframes) * course.count.unwrap_or(1.0);
    let place_of = |progress: f32| {
        if integer(property::PROGRESS_BEHAVIOR) == Some(COUNTS_DELAY) {
            (course.delay + whole) * progress
        } else {
            course.delay + whole * progress
        }
    };
    let time = {
        let mut memory = animation.memory.lock();
        memory.is_paused = !is_playing;
        memory
            .playhead
            .advance(moment.now(), is_playing, orders, place_of)
    };
    let stand = keyframes::value(keyframes, &course, time, start, mix_by_hue, solve)?;
    if !is_playing {
        return stand.value();
    }
    if orders.is_backward() && time <= 0.0 {
        animation.memory.lock().is_over = true;
        return stand.value();
    }
    match stand {
        Stand::Waiting => {
            moment.goes_on();
            None
        }
        Stand::Running(value) => {
            moment.goes_on();
            Some(value)
        }
        Stand::Over(value) => {
            animation.memory.lock().is_over = true;
            Some(value)
        }
    }
}

fn by_force(animation: &Resource, start: Quantity, moment: &Moment) -> Option<Quantity> {
    let plain = |property: u32| animation.plain_number(property);
    let force = match (plain(property::PERIOD), plain(property::ACCELERATION)) {
        (Some(period), _) => Force::Spring {
            damping: plain(property::DAMPING).unwrap_or(1.0),
            period,
        },
        (None, Some(acceleration)) => Force::Gravity {
            acceleration,
            restitution: plain(property::RESTITUTION).unwrap_or(0.0),
        },
        _ => return None,
    };
    let elapsed = {
        let mut memory = animation.memory.lock();
        memory
            .playhead
            .advance(moment.now(), true, Orders::NONE, |_| 0.0)
    };
    let time = elapsed - plain(property::DELAY).unwrap_or(0.0);
    let is_seen_early = animation.integer(property::DELAY_BEHAVIOR) == Some(1);
    if time < 0.0 {
        moment.goes_on();
        if !is_seen_early {
            return None;
        }
    }
    let mut is_over = true;
    let parts: Vec<f32> = (0..)
        .zip(start.parts())
        .map(|(index, start)| {
            let from = plain(property::INITIAL_VALUE + index).unwrap_or(*start);
            let to = plain(property::FINAL_VALUE + index).unwrap_or(*start);
            let speed = plain(property::SPEED + index).unwrap_or(0.0);
            let (distance, is_still) = force.distance(from - to, speed, time.max(0.0));
            is_over &= is_still;
            to + distance
        })
        .collect();
    if is_over {
        animation.memory.lock().is_over = true;
    } else {
        moment.goes_on();
    }
    Some(Quantity::new(start.kind(), &parts))
}

pub(super) fn has_ended(animation: &Resource) -> bool {
    animation.memory.lock().is_over
}

pub(super) fn ends(animation: &Resource) -> bool {
    match animation.kind {
        kind::KEYFRAMES => animation
            .plain_number(property::COUNT)
            .is_none_or(|count| count >= 0.0),
        kind::FORCES => true,
        _ => false,
    }
}

pub(super) fn left_behind(animation: &Node, parts: &mut [f32], moment: &Moment) {
    const AT_START: i64 = 1;
    const AT_END: i64 = 2;
    match animation.read().integer(property::STOP) {
        Some(AT_START) => return,
        Some(AT_END) => {
            let animation = animation.read();
            if let Program::Keyframes(keyframes) = &animation.program
                && let Some(end) = keyframes::end(keyframes)
            {
                match channels(&animation) {
                    Some(channels) => channels.put(&end, parts),
                    None => parts.copy_from_slice(&end.parts()[..parts.len()]),
                }
                return;
            }
        }
        _ => {}
    }
    animate(animation, parts, moment);
}
