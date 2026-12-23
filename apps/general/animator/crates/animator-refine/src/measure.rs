use animator_body::{Body, HumanPose, Side, Worlds};
use animator_fit::Physique;
use rikka_model_core::glam::Vec3Swizzles;

use crate::balance::imbalance;
use crate::contact::{Contacts, Point};
use crate::flow::mechanical;
use crate::joints::strained;
use crate::score::{upper_bones, worlds_of};
use crate::steady::tremble;
use crate::{FRAMES_PER_SECOND, FRAMES_PER_WORKER, HUMAN_HIPS, PARALLEL};

const CENTIMETRES: f32 = 100.0 * HUMAN_HIPS;

/// What is wrong with a motion, in units a person can judge. Lengths are those of an adult body.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Measures {
    /// The tremble of the joints, in degrees.
    pub tremble: f32,
    /// How fast planted feet slide, in centimetres per second.
    pub skating: f32,
    /// How far the feet that bear the body miss the floor, in centimetres.
    pub floating: f32,
    /// The share of frames in which a joint bends or hurries beyond what a body can do.
    pub strained: f32,
    /// The share of all movement that starts, runs or stops as only a machine does.
    pub mechanical: f32,
    /// How far the body's weight misses the feet, in centimetres.
    pub imbalance: f32,
    /// The share of frames in which a limb pierces the body, where the body's shape is known.
    pub pierced: Option<f32>,
}

/// What was wrong with a motion before it was refined, and what remains.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Comparison {
    pub before: Measures,
    pub after: Measures,
}

impl Measures {
    pub(crate) fn new(
        body: &Body,
        physique: Option<&Physique>,
        poses: &[HumanPose],
        contacts: &Contacts,
    ) -> Self {
        let worlds = worlds_of(body, poses);
        Self {
            tremble: tremble(body, poses, &upper_bones(body)).to_degrees(),
            skating: skating(body, &worlds, contacts) * CENTIMETRES,
            floating: contacts.floating(body, &worlds) * CENTIMETRES,
            strained: strained(body, poses),
            mechanical: mechanical(body, poses),
            imbalance: imbalance(body, &worlds, contacts) * CENTIMETRES,
            pierced: physique.map(|physique| {
                let pierced = PARALLEL
                    .grain(FRAMES_PER_WORKER)
                    .collect(poses.len(), |at| physique.is_pierced(body, &poses[at]));
                pierced.iter().filter(|pierced| **pierced).count() as f32 / poses.len() as f32
            }),
        }
    }
}

fn skating(body: &Body, worlds: &[Worlds], contacts: &Contacts) -> f32 {
    let mut slowest: [Vec<Option<f32>>; 2] = Side::BOTH.map(|_| vec![None; worlds.len()]);
    for (side, slowest) in Side::BOTH.into_iter().zip(&mut slowest) {
        for point in Point::BOTH {
            let place = |at: usize| point.place(body, &worlds[at], side).xz();
            for stand in contacts
                .stands(side, point)
                .iter()
                .filter(|stand| !stand.slides)
            {
                for at in stand.frames.clone().skip(1) {
                    let speed = place(at - 1).distance(place(at)) * FRAMES_PER_SECOND;
                    let slowest = slowest[at].get_or_insert(speed);
                    *slowest = slowest.min(speed);
                }
            }
        }
    }
    let speeds: Vec<f32> = slowest.into_iter().flatten().flatten().collect();
    speeds.iter().sum::<f32>() / speeds.len().max(1) as f32
}
