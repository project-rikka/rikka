use std::sync::Arc;
use std::time::Duration;

const BASE_SIZE: f32 = 25.0;
const LINE: f32 = 1.3;
const SEEK_BACK: Duration = Duration::from_millis(500);
const SEEK_AHEAD: Duration = Duration::from_secs(3);

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Kind {
    Scroll,
    Reverse,
    Top,
    Bottom,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Item {
    pub id: u64,
    pub at: Duration,
    pub text: Arc<str>,
    pub kind: Kind,
    pub size: f32,
    pub color: u32,
    pub weight: u8,
    pub own: bool,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Settings {
    pub crossing: Duration,
    pub fixed: Duration,
    pub area: f32,
    pub scale: f32,
    pub overlap: bool,
    pub scroll: bool,
    pub top: bool,
    pub bottom: bool,
    pub colored: bool,
    pub least_weight: u8,
    pub words: Vec<String>,
}

impl Default for Settings {
    fn default() -> Settings {
        Settings {
            crossing: Duration::from_secs(8),
            fixed: Duration::from_secs(4),
            area: 0.5,
            scale: 1.0,
            overlap: false,
            scroll: true,
            top: true,
            bottom: true,
            colored: true,
            least_weight: 0,
            words: Vec::new(),
        }
    }
}

impl Settings {
    #[must_use]
    pub fn admits(&self, item: &Item) -> bool {
        if item.own {
            return true;
        }
        let shown = match item.kind {
            Kind::Scroll | Kind::Reverse => self.scroll,
            Kind::Top => self.top,
            Kind::Bottom => self.bottom,
        };
        shown
            && (self.colored || item.color & 0x00FF_FFFF == 0x00FF_FFFF)
            && item.weight >= self.least_weight
            && !self
                .words
                .iter()
                .any(|word| !word.is_empty() && item.text.contains(word.as_str()))
    }

    fn lane_height(&self) -> f32 {
        BASE_SIZE * self.scale * LINE
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Placed {
    pub id: u64,
    pub text: Arc<str>,
    pub x: f32,
    pub y: f32,
    pub width: f32,
    pub size: f32,
    pub color: u32,
    pub own: bool,
}

#[derive(Clone, Copy, Debug)]
struct Occupant {
    at: Duration,
    width: f32,
}

#[derive(Clone, Debug)]
struct Shown {
    item: usize,
    lane: usize,
    width: f32,
}

#[derive(Debug, Default)]
pub struct Stage {
    items: Vec<Item>,
    shown: Vec<Shown>,
    flowing: Vec<Option<Occupant>>,
    against: Vec<Option<Occupant>>,
    tops: Vec<Option<Occupant>>,
    bottoms: Vec<Option<Occupant>>,
    next: usize,
    last: Option<Duration>,
    room: (f32, f32),
    settings: Option<Settings>,
}

impl Stage {
    #[must_use]
    pub fn new() -> Stage {
        Stage::default()
    }

    #[must_use]
    pub fn len(&self) -> usize {
        self.items.len()
    }

    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.items.is_empty()
    }

    pub fn clear(&mut self) {
        *self = Stage::new();
    }

    pub fn extend(&mut self, items: impl IntoIterator<Item = Item>) {
        let known: std::collections::HashSet<u64> = self.items.iter().map(|item| item.id).collect();
        let added: Vec<Item> = items
            .into_iter()
            .filter(|item| !known.contains(&item.id))
            .collect();
        if added.is_empty() {
            return;
        }
        let shown: Vec<u64> = self
            .shown
            .iter()
            .map(|shown| self.items[shown.item].id)
            .collect();
        let next_id = self.items.get(self.next).map(|item| (item.at, item.id));
        self.items.extend(added);
        self.items.sort_by_key(|item| (item.at, item.id));
        self.next = match next_id {
            Some(key) => self.items.partition_point(|item| (item.at, item.id) < key),
            None => match self.last {
                Some(last) => self.items.partition_point(|item| item.at <= last),
                None => 0,
            },
        };
        for (entry, id) in self.shown.iter_mut().zip(shown) {
            if let Some(at) = self.items.iter().position(|item| item.id == id) {
                entry.item = at;
            }
        }
    }

    pub fn forget_before(&mut self, moment: Duration) {
        let Some(settings) = &self.settings else {
            return;
        };
        let span = settings.crossing.max(settings.fixed);
        let cut = self.items[..self.next].partition_point(|item| item.at + span <= moment);
        if cut == 0 {
            return;
        }
        self.items.drain(..cut);
        self.next -= cut;
        for shown in &mut self.shown {
            shown.item -= cut;
        }
    }

    pub fn frame(
        &mut self,
        now: Duration,
        width: f32,
        height: f32,
        settings: &Settings,
        measure: &mut dyn FnMut(&str, f32) -> f32,
    ) -> Vec<Placed> {
        let jumped = self
            .last
            .is_none_or(|last| now + SEEK_BACK < last || now > last + SEEK_AHEAD);
        if jumped || self.room != (width, height) || self.settings.as_ref() != Some(settings) {
            self.restart(now, width, height, settings);
        }
        self.last = Some(now);
        while let Some(item) = self.items.get(self.next).filter(|item| item.at <= now) {
            let index = self.next;
            self.next += 1;
            if !settings.admits(item) {
                continue;
            }
            let size = item.size * settings.scale;
            let width_px = measure(&item.text, size);
            if let Some(lane) = self.seat(index, width_px, settings) {
                self.shown.push(Shown {
                    item: index,
                    lane,
                    width: width_px,
                });
            }
        }
        let items = &self.items;
        self.shown.retain(|shown| {
            let item = &items[shown.item];
            let span = match item.kind {
                Kind::Scroll | Kind::Reverse => settings.crossing,
                Kind::Top | Kind::Bottom => settings.fixed,
            };
            now < item.at + span
        });
        let lane = settings.lane_height();
        self.shown
            .iter()
            .map(|shown| {
                let item = &self.items[shown.item];
                let elapsed = now.saturating_sub(item.at).as_secs_f32();
                let speed = (width + shown.width) / settings.crossing.as_secs_f32();
                let (x, y) = match item.kind {
                    Kind::Scroll => (width - elapsed * speed, shown.lane as f32 * lane),
                    Kind::Reverse => (elapsed * speed - shown.width, shown.lane as f32 * lane),
                    Kind::Top => ((width - shown.width) / 2.0, shown.lane as f32 * lane),
                    Kind::Bottom => (
                        (width - shown.width) / 2.0,
                        height - (shown.lane as f32 + 1.0) * lane,
                    ),
                };
                Placed {
                    id: item.id,
                    text: Arc::clone(&item.text),
                    x,
                    y,
                    width: shown.width,
                    size: item.size * settings.scale,
                    color: item.color,
                    own: item.own,
                }
            })
            .collect()
    }

    fn restart(&mut self, now: Duration, width: f32, height: f32, settings: &Settings) {
        let lane = settings.lane_height();
        let flowing = ((height * settings.area.clamp(0.0, 1.0)) / lane)
            .floor()
            .max(1.0) as usize;
        let fixed = ((height / lane).floor() as usize / 2).max(1);
        self.shown.clear();
        self.flowing = vec![None; flowing];
        self.against = vec![None; flowing];
        self.tops = vec![None; fixed];
        self.bottoms = vec![None; fixed];
        self.room = (width, height);
        self.settings = Some(settings.clone());
        let back = settings.crossing.max(settings.fixed);
        self.next = self.items.partition_point(|item| item.at + back <= now);
    }

    fn seat(&mut self, index: usize, width_px: f32, settings: &Settings) -> Option<usize> {
        let item = &self.items[index];
        let occupant = Occupant {
            at: item.at,
            width: width_px,
        };
        let room = self.room.0;
        let crossing = settings.crossing.as_secs_f32();
        let lanes = match item.kind {
            Kind::Scroll => &mut self.flowing,
            Kind::Reverse => &mut self.against,
            Kind::Top => &mut self.tops,
            Kind::Bottom => &mut self.bottoms,
        };
        let fits = |previous: &Option<Occupant>| -> bool {
            let Some(previous) = previous else {
                return true;
            };
            let gap = occupant.at.saturating_sub(previous.at).as_secs_f32();
            match item.kind {
                Kind::Top | Kind::Bottom => gap >= settings.fixed.as_secs_f32(),
                Kind::Scroll | Kind::Reverse => {
                    let previous_speed = (room + previous.width) / crossing;
                    let speed = (room + occupant.width) / crossing;
                    let entered = previous.width / previous_speed <= gap;
                    let caught = gap + room / speed < crossing;
                    entered && !caught
                }
            }
        };
        let lane = match lanes.iter().position(fits) {
            Some(lane) => lane,
            None if settings.overlap || item.own => lanes
                .iter()
                .enumerate()
                .min_by_key(|(_, occupant)| occupant.map(|occupant| occupant.at))
                .map(|(lane, _)| lane)?,
            None => return None,
        };
        lanes[lane] = Some(occupant);
        Some(lane)
    }
}
