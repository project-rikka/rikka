use std::f32::consts::{PI, TAU};

use animator_body::Dof;
use animator_solve::{Handle, JointAxis};
use rikka_app::prelude::*;
use rikka_model::glam::Vec3;

use crate::easy::scene::Scene;
use crate::easy::style::{BALL, DIAL, DIAL_REACH, DIAL_STEPS, FRONT_SLACK, VIEW_DIAL};
use crate::strokes::{on_circle, to_segment};

const SLANT: f32 = 0.2;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(crate) enum Dial {
    Axis(Dof),
    View,
    Ball,
}

#[derive(Clone, Copy, Debug)]
pub(super) struct Spot {
    pub(super) world: Vec3,
    pub(super) at: Option<Point>,
    pub(super) front: bool,
    pub(super) allowed: bool,
}

#[derive(Clone, Debug)]
pub(super) struct Ring {
    pub(super) dial: Dial,
    pub(super) axis: Vec3,
    pub(super) spots: Vec<Spot>,
    pub(super) current: Option<Point>,
}

#[derive(Clone, Debug)]
pub(super) struct Dials {
    pub(super) handle: Handle,
    pub(super) centre: Vec3,
    pub(super) at: Point,
    pub(super) rings: Vec<Ring>,
}

struct Circle {
    centre: Vec3,
    axis: Vec3,
    across: Vec3,
    radius: f32,
    ahead: Vec3,
}

fn covers(turn: f32, (low, high): (f32, f32)) -> bool {
    high - low >= TAU || low + (turn - low).rem_euclid(TAU) <= high
}

fn across_of(axis: Vec3, candidates: [Vec3; 4]) -> Vec3 {
    candidates
        .into_iter()
        .filter_map(|candidate| {
            let flat = candidate.reject_from_normalized(axis);
            (flat.length() > candidate.length() * SLANT).then(|| flat.normalize())
        })
        .next()
        .unwrap_or_else(|| axis.any_orthonormal_vector())
}

impl Circle {
    fn ring(&self, scene: &Scene, dial: Dial, arc: Option<(f32, f32)>) -> Ring {
        let plane = (self.across, self.axis.cross(self.across));
        let point = |turn: f32| on_circle(self.centre, plane, self.radius, turn);
        let spots = (0..=DIAL_STEPS)
            .map(|step| {
                let turn = TAU * step as f32 / DIAL_STEPS as f32 - PI;
                let world = point(turn);
                Spot {
                    world,
                    at: scene.lens.project(world),
                    front: (world - self.centre).dot(self.ahead) <= FRONT_SLACK * self.radius,
                    allowed: arc.is_none_or(|arc| covers(turn, arc)),
                }
            })
            .collect();
        Ring {
            dial,
            axis: self.axis,
            spots,
            current: arc.and_then(|_| scene.lens.project(point(0.0))),
        }
    }
}

impl Dials {
    pub(super) fn of(scene: &Scene, handle: Handle) -> Option<Self> {
        let body = &scene.body;
        let worlds = &scene.shown;
        if !handle.fits(body) {
            return None;
        }
        let joint = handle.joint(body);
        let centre = worlds.position(joint);
        let at = scene.lens.project(centre)?;
        let (_, _, pixel) = scene.lens.sideways(centre);
        let ahead = scene.lens.ahead(centre);
        let reach = handle.point(body, worlds) - centre;
        let facing = worlds.rotation(joint) * Vec3::Z;
        let pose = &scene.pose_sample.pose;
        let limits = scene.limits();
        let mut rings: Vec<Ring> = handle
            .axes(body)
            .into_iter()
            .filter_map(|axis| {
                let direction = axis.direction(body, worlds)?.try_normalize()?;
                let circle = Circle {
                    centre,
                    axis: direction,
                    across: across_of(direction, [reach, facing, Vec3::Y, Vec3::X]),
                    radius: DIAL * pixel,
                    ahead,
                };
                let now = axis.angle(body, pose);
                let arc = axis
                    .range(body, pose, limits)
                    .map(|(low, high)| (low - now, high - now));
                Some(circle.ring(scene, Dial::Axis(axis.dof()), arc))
            })
            .collect();
        let toward = -ahead;
        let view = Circle {
            centre,
            axis: toward,
            across: across_of(toward, [Vec3::Y, Vec3::X, Vec3::Z, reach]),
            radius: VIEW_DIAL * pixel,
            ahead: Vec3::ZERO,
        };
        rings.push(view.ring(scene, Dial::View, None));
        Some(Self {
            handle,
            centre,
            at,
            rings,
        })
    }

    pub(super) fn ring(&self, dial: Dial) -> Option<&Ring> {
        self.rings.iter().find(|ring| ring.dial == dial)
    }

    pub(super) fn axis(&self, scene: &Scene, dial: Dial) -> Option<JointAxis> {
        match dial {
            Dial::Axis(dof) => self.handle.axis(&scene.body, dof),
            Dial::View | Dial::Ball => None,
        }
    }

    pub(super) fn ring_at(&self, at: Point) -> Option<(Dial, Vec3)> {
        self.rings
            .iter()
            .flat_map(|ring| {
                ring.spots.windows(2).filter_map(move |pair| {
                    let (from, to) = (pair[0], pair[1]);
                    if !(from.front && to.front) {
                        return None;
                    }
                    let away = to_segment(at, from.at?, to.at?);
                    let grip = match from.at?.distance(at) <= to.at?.distance(at) {
                        true => from.world,
                        false => to.world,
                    };
                    Some((ring.dial, grip, away))
                })
            })
            .filter(|(_, _, away)| *away <= DIAL_REACH)
            .min_by(|one, two| one.2.total_cmp(&two.2))
            .map(|(dial, grip, _)| (dial, grip))
    }

    pub(super) fn holds(&self, at: Point) -> bool {
        at.distance(self.at) <= BALL
    }
}
