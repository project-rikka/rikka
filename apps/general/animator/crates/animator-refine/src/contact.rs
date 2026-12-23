use std::ops::Range;

use animator_body::{Body, HumanBone, Side, Worlds};
use rikka_model_core::glam::Vec3;

use crate::FRAMES_PER_SECOND;
use crate::ground::{Ground, Stance};
use crate::series::{spans, speeds};

const ENTER_HEIGHT: f32 = 0.03;
const LEAVE_HEIGHT: f32 = 0.055;
const ENTER_SPEED: f32 = 0.25;
const LEAVE_SPEED: f32 = 0.5;
const SHORTEST: usize = 4;
const LONGEST_GAP: usize = 2;
const SLIDE_TRAVEL: f32 = 0.12;
const SLIDE_DIRECTNESS: f32 = 0.75;
const HOVER_HEIGHT: f32 = 0.08;
const HOVER_SPEED: f32 = 0.12;
const HOVER_TILT: f32 = 0.04;
const SHORTEST_HOVER: usize = 8;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Point {
    Heel,
    Toe,
}

impl Point {
    pub(crate) const BOTH: [Self; 2] = [Self::Heel, Self::Toe];

    pub(crate) fn place(self, body: &Body, worlds: &Worlds, side: Side) -> Vec3 {
        let sole = body.sole(side);
        let place = match self {
            Self::Heel => worlds.point(side.foot(), sole.heel),
            Self::Toe => worlds.point(side.toes(), sole.toe),
        };
        place / body.scale()
    }
}

#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Stand {
    pub(crate) frames: Range<usize>,
    pub(crate) slides: bool,
}

#[derive(Clone, Debug)]
pub(crate) struct Contacts {
    pub(crate) ground: Ground,
    stands: [[Vec<Stand>; 2]; 2],
}

impl Contacts {
    pub(crate) fn new(body: &Body, worlds: &[Worlds]) -> Self {
        let feet = Side::BOTH.map(|side| {
            Point::BOTH.map(|point| {
                let places = worlds
                    .iter()
                    .map(|worlds| point.place(body, worlds, side))
                    .collect();
                Track::new(places)
            })
        });
        let stances: Vec<Stance> = worlds
            .iter()
            .enumerate()
            .map(|(at, worlds)| {
                let (sole, speed) = feet
                    .as_flattened()
                    .iter()
                    .map(|track| (track.places[at].y, track.speeds[at]))
                    .min_by(|one, other| one.0.total_cmp(&other.0))
                    .unwrap_or_default();
                Stance {
                    sole,
                    speed,
                    hips: worlds.position(HumanBone::Hips).y / body.scale(),
                }
            })
            .collect();
        let ground = Ground::new(&stances);
        let stands = feet.map(|foot| {
            let under = under(&foot, &ground.floor);
            foot.map(|track| track.stands(&under))
        });
        Self { ground, stands }
    }

    pub(crate) fn stands(&self, side: Side, point: Point) -> &[Stand] {
        &self.stands[side as usize][point as usize]
    }

    pub(crate) fn touches(&self, side: Side, point: Point) -> Vec<bool> {
        let mut touches = vec![false; self.ground.floor.len()];
        for stand in self.stands(side, point) {
            touches[stand.frames.clone()].fill(true);
        }
        touches
    }

    pub(crate) fn planted(&self, side: Side) -> Vec<bool> {
        let [heel, toe] = Point::BOTH.map(|point| self.touches(side, point));
        heel.into_iter()
            .zip(toe)
            .map(|(heel, toe)| heel || toe)
            .collect()
    }

    pub(crate) fn floating(&self, body: &Body, worlds: &[Worlds]) -> f32 {
        let misses: Vec<f32> = worlds
            .iter()
            .zip(&self.ground.bears)
            .filter(|(_, bears)| **bears)
            .map(|(worlds, _)| {
                Side::BOTH
                    .map(|side| body.sole_height(worlds, side))
                    .into_iter()
                    .fold(f32::MAX, f32::min)
                    .abs()
                    / body.scale()
            })
            .collect();
        misses.iter().sum::<f32>() / misses.len().max(1) as f32
    }
}

struct Track {
    places: Vec<Vec3>,
    speeds: Vec<f32>,
}

fn under(foot: &[Track; 2], floor: &[f32]) -> Vec<f32> {
    let [heel, toe] = foot;
    let hovers: Vec<Option<f32>> = (0..floor.len())
        .map(|at| {
            let (low, high) = match heel.places[at].y < toe.places[at].y {
                true => (heel, toe),
                false => (toe, heel),
            };
            let height = low.places[at].y - floor[at];
            let is_level = high.places[at].y - low.places[at].y < HOVER_TILT;
            let is_still = heel.speeds[at].max(toe.speeds[at]) < HOVER_SPEED;
            let hovers = (ENTER_HEIGHT..HOVER_HEIGHT).contains(&height);
            (hovers && is_level && is_still).then_some(height)
        })
        .collect();
    let mut under = floor.to_vec();
    for span in spans(floor.len(), |at| hovers[at].is_some()) {
        if span.len() >= SHORTEST_HOVER {
            for at in span {
                under[at] += hovers[at].unwrap_or(0.0);
            }
        }
    }
    under
}

impl Track {
    fn new(places: Vec<Vec3>) -> Self {
        let speeds = speeds(&places)
            .into_iter()
            .map(|speed| speed * FRAMES_PER_SECOND)
            .collect();
        Self { places, speeds }
    }

    fn stands(&self, under: &[f32]) -> Vec<Stand> {
        let mut spans: Vec<Range<usize>> = Vec::new();
        let mut open: Option<usize> = None;
        let mut close = |from: usize, to: usize| match spans.last_mut() {
            Some(last) if from - last.end <= LONGEST_GAP => last.end = to,
            _ => spans.push(from..to),
        };
        for (at, ((place, speed), under)) in
            self.places.iter().zip(&self.speeds).zip(under).enumerate()
        {
            let height = place.y - under;
            match open {
                None if height < ENTER_HEIGHT && *speed < ENTER_SPEED => open = Some(at),
                Some(from) if height >= LEAVE_HEIGHT || *speed >= LEAVE_SPEED => {
                    close(from, at);
                    open = None;
                }
                _ => {}
            }
        }
        if let Some(from) = open {
            close(from, self.places.len());
        }
        spans
            .into_iter()
            .filter(|span| span.len() >= SHORTEST)
            .map(|frames| Stand {
                slides: slides(&self.places[frames.clone()]),
                frames,
            })
            .collect()
    }
}

fn slides(track: &[Vec3]) -> bool {
    let flat = |point: Vec3| point.with_y(0.0);
    let travelled: f32 = track
        .windows(2)
        .map(|pair| flat(pair[1] - pair[0]).length())
        .sum();
    let gained = flat(track[track.len() - 1] - track[0]).length();
    gained > SLIDE_TRAVEL && gained > SLIDE_DIRECTNESS * travelled
}
