use rikka_nt_motion::{Bonds, Glide, Pace};
use std::sync::{Arc, Weak};

use rikka_sync::RwLock;

use super::animation::{self, Moment};
use super::batch::Value;
use super::messenger::{Message, Rest, TrackerPhase};
use super::news::News;
use super::resources::{Node, Resource};

mod property {
    pub(super) const POSITION: u32 = 1;
    pub(super) const SCALE: u32 = 2;
    pub(super) const WANTED_POSITION: u32 = 8;
    pub(super) const CLAMPS: u32 = 10;
    pub(super) const KEEPS_SCALE_ANIMATION: u32 = 11;
    pub(super) const POSITION_REQUEST: u32 = 12;
    pub(super) const WANTED_WAY: u32 = 14;
    pub(super) const CLAMPS_WAY: u32 = 16;
    pub(super) const WAY_REQUEST: u32 = 17;
    pub(super) const POSITION_ANIMATION: u32 = 18;
    pub(super) const POSITION_ANIMATION_REQUEST: u32 = 19;
    pub(super) const LEAST_POSITION: u32 = 23;
    pub(super) const MOST_POSITION: u32 = 26;
    pub(super) const LEAST_SCALE: u32 = 29;
    pub(super) const MOST_SCALE: u32 = 30;
    pub(super) const WANTED_SCALE: u32 = 31;
    pub(super) const SCALE_REQUEST: u32 = 32;
    pub(super) const SCALE_ANIMATION: u32 = 33;
    pub(super) const SCALE_ANIMATION_REQUEST: u32 = 34;
    pub(super) const SCALE_CENTER: u32 = 35;
    pub(super) const RESTS: u32 = 37;
    pub(super) const KINDS_OF_RESTS: u32 = 41;
    pub(super) const WANTED_SPEED: u32 = 45;
    pub(super) const SPEED_REQUEST: u32 = 47;
    pub(super) const WANTED_SCALE_SPEED: u32 = 48;
    pub(super) const SCALE_SPEED_CENTER: u32 = 49;
    pub(super) const SCALE_SPEED_REQUEST: u32 = 51;
    pub(super) const POSITION_X: u32 = 52;
    pub(super) const POSITION_Y: u32 = 53;
    pub(super) const SAME_SCALE: u32 = 54;
    pub(super) const RESTING_POSITION: u32 = 56;
    pub(super) const RESTING_SCALE: u32 = 57;
    pub(super) const SPEED: u32 = 58;
    pub(super) const SCALE_SPEED: u32 = 59;
    pub(super) const IS_STILL: u32 = 60;
    pub(super) const DECAY: u32 = 62;
    pub(super) const SCALE_DECAY: u32 = 64;
    pub(super) const SHIFT: u32 = 65;
    pub(super) const IS_FROM_REQUEST: u32 = 69;
}

const PARTS: usize = 3;
const SCALE: usize = 2;
const PACES: [Pace; PARTS] = [
    Pace {
        least: 30.0,
        most: 11_000.0,
    },
    Pace {
        least: 30.0,
        most: 11_000.0,
    },
    Pace {
        least: 0.05,
        most: 5.0,
    },
];

#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) enum Request {
    Position,
    PositionBy,
    PositionAnimation,
    Speed,
    Scale,
    ScaleAnimation,
    ScaleSpeed,
    Shift { part: usize, way: f32, past: f32 },
}

impl Request {
    pub(super) fn of(property: u32, value: &Value) -> Option<Self> {
        Some(match property {
            property::SHIFT => {
                let Value::Bytes(bytes) = value else {
                    return None;
                };
                let (words, _) = bytes.as_chunks();
                let [part, way, past] = words.first_chunk::<3>()?.map(u32::from_le_bytes);
                Self::Shift {
                    part: Some(part as usize).filter(|part| *part < SCALE)?,
                    way: f32::from_bits(way),
                    past: f32::from_bits(past),
                }
            }
            property::POSITION_REQUEST => Self::Position,
            property::WAY_REQUEST => Self::PositionBy,
            property::POSITION_ANIMATION_REQUEST => Self::PositionAnimation,
            property::SPEED_REQUEST => Self::Speed,
            property::SCALE_REQUEST => Self::Scale,
            property::SCALE_ANIMATION_REQUEST => Self::ScaleAnimation,
            property::SCALE_SPEED_REQUEST => Self::ScaleSpeed,
            _ => return None,
        })
    }

    fn number_at(self) -> Option<u32> {
        Some(match self {
            Self::Shift { .. } => return None,
            Self::Position => property::POSITION_REQUEST,
            Self::PositionBy => property::WAY_REQUEST,
            Self::PositionAnimation => property::POSITION_ANIMATION_REQUEST,
            Self::Speed => property::SPEED_REQUEST,
            Self::Scale => property::SCALE_REQUEST,
            Self::ScaleAnimation => property::SCALE_ANIMATION_REQUEST,
            Self::ScaleSpeed => property::SCALE_SPEED_REQUEST,
        })
    }
}

#[derive(Clone, Debug)]
pub(super) struct Stand {
    values: [f32; PARTS],
    phase: TrackerPhase,
    request: i32,
    glides: [Option<Glide>; PARTS],
    position_animation: Option<Node>,
    scale_animation: Option<Node>,
    center: [f32; 2],
    speeds: [f32; PARTS],
    told: [f32; PARTS],
    ends: Ends,
    is_led: bool,
}

impl Default for Stand {
    fn default() -> Self {
        const START: [f32; PARTS] = [0.0, 0.0, 1.0];
        Self {
            values: START,
            phase: TrackerPhase::Idle,
            request: 0,
            glides: Default::default(),
            position_animation: None,
            scale_animation: None,
            center: [0.0; 2],
            speeds: [0.0; PARTS],
            told: START,
            ends: [[0.0; 2]; PARTS],
            is_led: false,
        }
    }
}

type Ends = [[f32; 2]; PARTS];

fn ends_of(tracker: &Resource, moment: &Moment) -> Ends {
    let [left, upper] = tracker.parts(property::LEAST_POSITION, [0.0; 2], moment);
    let [right, lower] = tracker.parts(property::MOST_POSITION, [0.0; 2], moment);
    let least = tracker.number(property::LEAST_SCALE, 1.0, moment);
    let most = tracker.number(property::MOST_SCALE, 1.0, moment);
    [[left, right], [upper, lower], [least, most]]
}

fn within(value: f32, [least, most]: [f32; 2]) -> f32 {
    value.min(most).max(least)
}

impl Stand {
    fn scale_to(&mut self, scale: f32, ends: &Ends) {
        let scale = within(scale, ends[SCALE]);
        let ratio = scale / self.values[SCALE].max(f32::MIN_POSITIVE);
        for ((value, center), ends) in self.values.iter_mut().zip(self.center).zip(ends) {
            *value = within((*value + center) * ratio - center, *ends);
        }
        self.values[SCALE] = scale;
    }

    fn is_moving(&self) -> bool {
        self.glides.iter().any(Option::is_some)
            || self.position_animation.is_some()
            || self.scale_animation.is_some()
    }

    fn stop(&mut self) {
        self.glides = Default::default();
        self.position_animation = None;
        self.scale_animation = None;
        self.speeds = [0.0; PARTS];
        self.is_led = false;
    }

    fn resting(&self, part: usize) -> f32 {
        self.glides[part]
            .as_ref()
            .map_or(self.values[part], Glide::end)
    }

    fn rest(&self, natural: [f32; PARTS], modified: [Option<f32>; PARTS]) -> Rest {
        let speeds = [0, 1, SCALE].map(|part| self.glides[part].as_ref().map_or(0.0, Glide::speed));
        Rest {
            natural,
            modified: std::array::from_fn(|part| modified[part].unwrap_or(natural[part])),
            is_position_modified: modified[..SCALE].iter().any(Option::is_some),
            is_scale_modified: modified[SCALE].is_some(),
            speeds,
        }
    }
}

fn set_off(tracker: &Resource, stand: &mut Stand, moment: &Moment) -> Rest {
    let natural = std::array::from_fn(|part| stand.resting(part));
    *tracker.stand.lock() = stand.clone();
    let modified: [Option<f32>; PARTS] = std::array::from_fn(|part| {
        stand.glides[part].as_ref()?;
        modified_rest(tracker, part as u32, moment)
    });
    let rest = stand.rest(natural, modified);
    for (glide, end) in stand.glides.iter_mut().zip(modified) {
        if let (Some(glide), Some(end)) = (glide, end) {
            glide.end_at(end);
        }
    }
    rest
}

fn modified_rest(tracker: &Resource, part: u32, moment: &Moment) -> Option<f32> {
    const PAIRS: u32 = 10;
    const IS_VALUE: u32 = 1;
    let choice = tracker.reference(property::RESTS + part)?.read();
    let (kinds, _) = tracker
        .bytes(property::KINDS_OF_RESTS + part)?
        .as_chunks::<4>();
    let solve = |formula: &Node| {
        let mut value = [0.0];
        animation::animate(formula, &mut value, moment);
        value[0]
    };
    let (pairs, _) = choice.references(PAIRS).as_chunks::<2>();
    let [_, value] = pairs
        .iter()
        .zip(kinds)
        .filter(|(_, kind)| u32::from_le_bytes(**kind) == IS_VALUE)
        .map(|(pair, _)| pair)
        .find(|[condition, _]| solve(condition) != 0.0)?;
    Some(solve(value))
}

fn kept(tracker: &Resource, part: usize) -> f32 {
    const USUAL: f32 = 0.95;
    const USUAL_SCALE: f32 = 0.985;
    let decay = if part == SCALE {
        tracker
            .plain_number(property::SCALE_DECAY)
            .unwrap_or(USUAL_SCALE)
    } else {
        let decay = tracker.plain_number(property::DECAY + part as u32);
        decay.unwrap_or(USUAL)
    };
    (1.0 - decay).clamp(0.0, 1.0)
}

#[derive(Clone, Copy, Debug)]
enum Entry {
    Still,
    Custom,
    Gliding(Rest),
}

#[derive(Debug)]
struct Tracked {
    key: u64,
    tracker: Weak<RwLock<Resource>>,
    callback: Option<u32>,
    requests: Vec<Request>,
    messages: Vec<Message>,
    entered: Vec<Entry>,
}

#[derive(Debug)]
struct Lead {
    values: [f32; PARTS],
    speeds: [f32; PARTS],
    entered: Vec<Entry>,
}

#[derive(Debug, Default)]
pub(super) struct Trackers {
    all: Vec<Tracked>,
    bonds: Bonds<u64>,
    last_key: u64,
}

impl Trackers {
    pub(super) fn add(&mut self, tracker: &Node) {
        self.last_key += 1;
        self.all.push(Tracked {
            key: self.last_key,
            tracker: Arc::downgrade(tracker),
            callback: None,
            requests: Vec::new(),
            messages: Vec::new(),
            entered: Vec::new(),
        });
    }

    pub(super) fn bind(&mut self, one: &Node, other: &Node, parts: u32) {
        let [one, other] = [one, other].map(|tracker| self.get(tracker).map(|known| known.key));
        if let (Some(one), Some(other)) = (one, other) {
            self.bonds.bind(one, other, parts);
        }
    }

    fn get(&mut self, tracker: &Node) -> Option<&mut Tracked> {
        self.all
            .iter_mut()
            .find(|known| std::ptr::eq(known.tracker.as_ptr(), Arc::as_ptr(tracker)))
    }

    pub(super) fn watch(&mut self, tracker: &Node, callback: u32) {
        if let Some(tracked) = self.get(tracker) {
            tracked.callback = Some(callback);
        }
    }

    pub(super) fn ask(&mut self, tracker: &Node, request: Request) {
        if let Some(tracked) = self.get(tracker) {
            if !matches!(request, Request::Shift { .. }) {
                tracked.requests.retain(|known| *known != request);
            }
            tracked.requests.push(request);
        }
    }

    pub(super) fn step(&mut self, moment: &Moment) -> Vec<News> {
        let is_gone = |tracked: &mut Tracked| tracked.tracker.strong_count() == 0;
        for gone in self.all.extract_if(.., is_gone) {
            self.bonds.forget(gone.key);
        }
        for index in 0..self.all.len() {
            let key = self.all[index].key;
            let may_be_led = self.bonds.holds(key);
            if let Some(lead) = self.all[index].step(may_be_led, moment) {
                self.lead_others(key, &lead);
            }
        }
        let mut news = Vec::new();
        for tracked in &mut self.all {
            let messages = tracked.messages.drain(..);
            if let Some(callback) = tracked.callback {
                news.extend(messages.map(|message| (callback, message)));
            }
        }
        news
    }

    fn lead_others(&mut self, leader: u64, lead: &Lead) {
        for (key, parts) in self.bonds.led_by(leader) {
            if let Some(led) = self.all.iter_mut().find(|known| known.key == key) {
                led.follow(lead, parts);
            }
        }
    }

    pub(super) fn clear(&mut self) {
        self.all.clear();
        self.bonds.clear();
    }
}

impl Tracked {
    fn step(&mut self, may_be_led: bool, moment: &Moment) -> Option<Lead> {
        let tracker = self.tracker.upgrade()?;
        let tracker = tracker.read();
        let ends = ends_of(&tracker, moment);
        let mut stand = tracker.stand.lock().clone();
        let before = stand.values;
        stand.is_led &= may_be_led;
        self.move_on(&mut stand, &ends, moment);
        for request in std::mem::take(&mut self.requests) {
            self.fulfil(request, &tracker, &mut stand, &ends, moment);
        }
        if stand.phase == TrackerPhase::Idle && stand.ends != ends {
            for (value, ends) in stand.values.iter_mut().zip(ends) {
                *value = within(*value, ends);
            }
        }
        stand.ends = ends;
        self.tell_values(&mut stand);
        if stand.is_moving() {
            moment.goes_on();
        }
        let lead = Lead {
            values: stand.values,
            speeds: stand.speeds,
            entered: std::mem::take(&mut self.entered),
        };
        *tracker.stand.lock() = stand;
        (lead.values != before || !lead.entered.is_empty()).then_some(lead)
    }

    fn follow(&mut self, lead: &Lead, parts: u32) {
        let Some(tracker) = self.tracker.upgrade() else {
            return;
        };
        let tracker = tracker.read();
        let mut stand = tracker.stand.lock();
        let is_bound = |part: usize| parts & 1 << part != 0;
        for part in (0..PARTS).filter(|part| is_bound(*part)) {
            stand.values[part] = lead.values[part];
            stand.speeds[part] = lead.speeds[part];
            stand.glides[part] = None;
        }
        if (0..SCALE).any(is_bound) {
            stand.position_animation = None;
        }
        if is_bound(SCALE) {
            stand.scale_animation = None;
        }
        for entry in &lead.entered {
            let (phase, message) = match entry {
                Entry::Gliding(rest) => {
                    let rest = rest.with_still_parts(|part| !is_bound(part), stand.values);
                    let message = Message::tracker_glides(&rest, 0, true);
                    (TrackerPhase::Inertia, message)
                }
                Entry::Still => {
                    let phase = TrackerPhase::Idle;
                    (phase, Message::tracker_entered(phase, 0, true))
                }
                Entry::Custom => {
                    let phase = TrackerPhase::CustomAnimation;
                    (phase, Message::tracker_entered(phase, 0, true))
                }
            };
            stand.phase = phase;
            stand.is_led = phase != TrackerPhase::Idle;
            stand.request = 0;
            self.messages.push(message);
        }
        self.tell_values(&mut stand);
    }

    fn move_on(&mut self, stand: &mut Stand, ends: &Ends, moment: &Moment) {
        let now = moment.now();
        for (part, ends_of_part) in ends.iter().enumerate() {
            let Some(glide) = &mut stand.glides[part] else {
                continue;
            };
            let (value, is_over) = glide.at(now, *ends_of_part);
            stand.speeds[part] = if is_over { 0.0 } else { glide.speed_at(now) };
            if is_over {
                stand.glides[part] = None;
            }
            if part == SCALE {
                stand.scale_to(value, ends);
            } else {
                stand.values[part] = value;
            }
        }
        if let Some(animation) = stand.position_animation.clone() {
            let [x, y, _] = stand.values;
            let mut position = [x, y, 0.0];
            animation::animate(&animation, &mut position, moment);
            for part in 0..SCALE {
                stand.values[part] = within(position[part], ends[part]);
            }
            if animation::has_ended(&animation.read()) {
                stand.position_animation = None;
            }
        }
        if let Some(animation) = stand.scale_animation.clone() {
            let mut scale = [stand.values[SCALE]];
            animation::animate(&animation, &mut scale, moment);
            stand.scale_to(scale[0], ends);
            if animation::has_ended(&animation.read()) {
                stand.scale_animation = None;
            }
        }
        if stand.phase != TrackerPhase::Idle && !stand.is_moving() && !stand.is_led {
            self.tell_values(stand);
            self.enter(stand, TrackerPhase::Idle);
        }
    }

    fn fulfil(
        &mut self,
        request: Request,
        tracker: &Resource,
        stand: &mut Stand,
        ends: &Ends,
        moment: &Moment,
    ) {
        let number = |property: u32| tracker.plain_number(property).unwrap_or(0.0);
        let pair = |property: u32| [number(property), number(property + 1)];
        let clamps = |property: u32| tracker.integer(property).unwrap_or(0) == 0;
        self.tell_values(stand);
        if let Some(number) = request.number_at() {
            stand.request = tracker.integer(number).unwrap_or(0) as i32;
        }
        match request {
            Request::Shift { part, way, past } => {
                if stand.values[part] > past {
                    stand.values[part] += way;
                    if let Some(glide) = &mut stand.glides[part] {
                        glide.shift(way);
                    }
                }
            }
            Request::Position | Request::PositionBy => {
                let (wanted, is_clamped) = if request == Request::Position {
                    (pair(property::WANTED_POSITION), clamps(property::CLAMPS))
                } else {
                    let [x, y] = pair(property::WANTED_WAY);
                    let way = [stand.values[0] + x, stand.values[1] + y];
                    (way, clamps(property::CLAMPS_WAY))
                };
                let kept = (tracker.integer(property::KEEPS_SCALE_ANIMATION) == Some(1))
                    .then(|| stand.scale_animation.take())
                    .flatten();
                stand.stop();
                stand.scale_animation = kept;
                for part in 0..SCALE {
                    stand.values[part] = if is_clamped {
                        within(wanted[part], ends[part])
                    } else {
                        wanted[part]
                    };
                }
                self.answer(stand);
            }
            Request::Scale => {
                stand.stop();
                stand.center = pair(property::SCALE_CENTER);
                stand.scale_to(number(property::WANTED_SCALE), ends);
                self.answer(stand);
            }
            Request::PositionAnimation => {
                stand.glides = Default::default();
                stand.position_animation = tracker.reference(property::POSITION_ANIMATION).cloned();
                self.enter(stand, TrackerPhase::CustomAnimation);
            }
            Request::ScaleAnimation => {
                stand.glides = Default::default();
                stand.center = pair(property::SCALE_CENTER);
                stand.scale_animation = tracker.reference(property::SCALE_ANIMATION).cloned();
                self.enter(stand, TrackerPhase::CustomAnimation);
            }
            Request::Speed | Request::ScaleSpeed => {
                let added = if request == Request::Speed {
                    let [x, y] = pair(property::WANTED_SPEED);
                    [x, y, 0.0]
                } else {
                    stand.center = pair(property::SCALE_SPEED_CENTER);
                    [0.0, 0.0, number(property::WANTED_SCALE_SPEED)]
                };
                let speeds = stand.speeds;
                stand.stop();
                stand.glides = std::array::from_fn(|part| {
                    let speed = speeds[part] + added[part];
                    let kept = kept(tracker, part);
                    Glide::new(stand.values[part], speed, kept, PACES[part], moment.now())
                });
                let rest = set_off(tracker, stand, moment);
                stand.phase = TrackerPhase::Inertia;
                self.messages
                    .push(Message::tracker_glides(&rest, stand.request, false));
                self.entered.push(Entry::Gliding(rest));
                if !stand.is_moving() {
                    self.settle(stand);
                }
            }
        }
    }

    fn answer(&mut self, stand: &mut Stand) {
        self.tell_values_again(stand);
        self.settle(stand);
    }

    fn settle(&mut self, stand: &mut Stand) {
        self.tell_values(stand);
        if stand.phase != TrackerPhase::Idle && !stand.is_moving() {
            self.enter(stand, TrackerPhase::Idle);
        }
    }

    fn enter(&mut self, stand: &mut Stand, phase: TrackerPhase) {
        stand.phase = phase;
        stand.is_led = false;
        self.messages
            .push(Message::tracker_entered(phase, stand.request, false));
        if phase == TrackerPhase::Idle {
            stand.request = 0;
            self.entered.push(Entry::Still);
        } else {
            self.entered.push(Entry::Custom);
        }
    }

    fn tell_values(&mut self, stand: &mut Stand) {
        if stand.told != stand.values {
            self.tell_values_again(stand);
        }
    }

    fn tell_values_again(&mut self, stand: &mut Stand) {
        stand.told = stand.values;
        let [x, y, scale] = stand.values;
        self.messages
            .push(Message::tracker_moved([x, y, 0.0], scale, stand.request));
    }
}

pub(super) fn fill(tracker: &Resource, property: u32, parts: &mut [f32]) -> bool {
    let stand = tracker.stand.lock();
    let [x, y, scale] = stand.values;
    let is_still = f32::from(u8::from(stand.phase == TrackerPhase::Idle));
    let is_inertia = f32::from(u8::from(stand.phase == TrackerPhase::Inertia));
    let values = match property {
        property::POSITION => [x, y, 0.0],
        property::RESTING_POSITION => [stand.resting(0), stand.resting(1), 0.0],
        property::SPEED => [stand.speeds[0], stand.speeds[1], 0.0],
        property::SCALE | property::SAME_SCALE => [scale; 3],
        property::POSITION_X => [x; 3],
        property::POSITION_Y => [y; 3],
        property::RESTING_SCALE => [stand.resting(SCALE); 3],
        property::SCALE_SPEED => [stand.speeds[SCALE]; 3],
        property::IS_STILL => [is_still; 3],
        property::IS_FROM_REQUEST => [is_inertia; 3],
        _ => return false,
    };
    for (part, value) in parts.iter_mut().zip(values) {
        *part = value;
    }
    true
}
