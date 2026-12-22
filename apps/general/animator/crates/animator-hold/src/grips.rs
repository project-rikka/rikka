use std::hash::{Hash, Hasher};
use std::sync::Arc;

use animator_body::Side;
use rikka_mmd::FRAMES_PER_SECOND;
use rikka_model_core::Instance;
use rikka_model_core::glam::Vec3;
use rikka_physics_tailor::{
    Arm, ClothAsset, Fastening, Grab, Handling, MAX_GRABS, ParticlePick, Touch,
};
use rustc_hash::FxHasher;

use crate::hold::{Grip, Hold, Holder};
use crate::holds::{HoldId, Holds};
use crate::pinches::Pinches;

#[derive(Clone, Copy, Debug)]
pub struct Performer<'a> {
    pub key: u64,
    pub name: &'a str,
    pub instance: &'a Instance,
    pub pinches: Pinches,
    pub holds: Option<&'a Holds>,
    pub cloth_asset: Option<&'a Arc<ClothAsset>>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct GripPoint {
    pub id: HoldId,
    pub holder: Holder,
    pub point: Vec3,
}

#[must_use]
pub fn handling(time: f32, performers: &[Performer<'_>]) -> Vec<Handling> {
    let frame = time * FRAMES_PER_SECOND;
    let mut handling = vec![Handling::default(); performers.len()];
    for (holder, performer) in performers.iter().enumerate() {
        for (_, hold, strength) in performer
            .holds
            .into_iter()
            .flat_map(|holds| holds.active(frame))
        {
            let touching = match (hold.grip, hold.hand()) {
                (Grip::Touch, Some(Side::Left)) => Some(Arm::Left),
                (Grip::Touch, Some(Side::Right)) => Some(Arm::Right),
                _ => None,
            };
            if let Some(arm) = touching {
                handling[holder].touches.push(Touch {
                    arm,
                    grip: strength,
                });
                if !hold.loosens {
                    continue;
                }
            }
            let Some((owner, asset, pick)) = held(performers, holder, hold) else {
                continue;
            };
            if hold.loosens {
                loosen(
                    &mut handling[owner].fastenings,
                    Fastening {
                        piece: asset.pieces[pick.piece].key,
                        hold: 1.0 - strength,
                    },
                );
            }
            if touching.is_none()
                && let Some(point) = point_of(performer, hold.holder)
                && handling[owner].grabs.len() < MAX_GRABS
            {
                handling[owner].grabs.push(Grab {
                    id: identity(performer.key, hold),
                    pick: Arc::new(pick),
                    point,
                    strength,
                });
            }
        }
    }
    handling
}

fn loosen(fastenings: &mut Vec<Fastening>, wanted: Fastening) {
    match fastenings
        .iter_mut()
        .find(|fastening| fastening.piece == wanted.piece)
    {
        Some(fastening) => fastening.hold = fastening.hold.min(wanted.hold),
        None => fastenings.push(wanted),
    }
}

#[must_use]
pub fn grip_points(time: f32, performers: &[Performer<'_>], holder: usize) -> Vec<GripPoint> {
    let frame = (time * FRAMES_PER_SECOND).round().max(0.0) as u32;
    let Some(holds) = performers.get(holder).and_then(|performer| performer.holds) else {
        return Vec::new();
    };
    holds
        .holding(frame)
        .filter_map(|(id, hold)| {
            held(performers, holder, hold)?;
            Some(GripPoint {
                id,
                holder: hold.holder,
                point: point_of(&performers[holder], hold.holder)?,
            })
        })
        .collect()
}

fn owner_of(performers: &[Performer<'_>], holder: usize, hold: &Hold) -> Option<usize> {
    match &hold.target.figure {
        None => Some(holder),
        Some(name) => performers
            .iter()
            .enumerate()
            .find(|(at, performer)| *at != holder && performer.name == name)
            .map(|(at, _)| at),
    }
}

fn point_of(performer: &Performer<'_>, holder: Holder) -> Option<Vec3> {
    let instance = performer.instance;
    match holder {
        Holder::Hand(side) => performer.pinches.point(side, instance),
        Holder::Pin { node, at } => {
            let world = instance.worlds().get(node as usize)?;
            Some((instance.transform() * *world).transform_point3(at))
        }
    }
}

fn held<'a>(
    performers: &[Performer<'a>],
    holder: usize,
    hold: &Hold,
) -> Option<(usize, &'a ClothAsset, ParticlePick)> {
    let owner = owner_of(performers, holder, hold)?;
    let asset = performers[owner].cloth_asset?;
    let pick = asset.pick(hold.target.at, hold.target.reach)?;
    Some((owner, asset, pick))
}

fn identity(holder: u64, hold: &Hold) -> u64 {
    let mut hasher = FxHasher::default();
    holder.hash(&mut hasher);
    hold.from.hash(&mut hasher);
    match hold.holder {
        Holder::Hand(side) => side.hash(&mut hasher),
        Holder::Pin { node, at } => {
            node.hash(&mut hasher);
            at.to_array().map(f32::to_bits).hash(&mut hasher);
        }
    }
    hold.target
        .at
        .to_array()
        .map(f32::to_bits)
        .hash(&mut hasher);
    hasher.finish()
}
