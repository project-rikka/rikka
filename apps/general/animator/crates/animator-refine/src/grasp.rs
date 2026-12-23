use animator_body::{Body, HumanBone, HumanPose, Joint, Side, Worlds};
use animator_solve::{reach, smoothstep};
use rikka_spatial::closest_point_on_segment;

use crate::score::Score;
use crate::series::box_mean;
use crate::{FRAMES_PER_WORKER, PARALLEL};

const CLASPED: (f32, f32) = (0.1, 0.18);
const TOUCHING: f32 = 0.05;
const SETTLING: usize = 3;
const EASING: usize = 6;
const TOUCHED: [(HumanBone, HumanBone); 9] = [
    (HumanBone::Head, HumanBone::Head),
    (HumanBone::Neck, HumanBone::Head),
    (HumanBone::UpperChest, HumanBone::Neck),
    (HumanBone::Spine, HumanBone::UpperChest),
    (HumanBone::Hips, HumanBone::Spine),
    (HumanBone::LeftUpperLeg, HumanBone::LeftLowerLeg),
    (HumanBone::RightUpperLeg, HumanBone::RightLowerLeg),
    (HumanBone::LeftLowerLeg, HumanBone::LeftFoot),
    (HumanBone::RightLowerLeg, HumanBone::RightFoot),
];

#[derive(Clone, Copy, Debug)]
struct Touch {
    bone: HumanBone,
    weight: f32,
}

pub(crate) struct Grasps<'a> {
    worlds: Vec<Worlds>,
    clasp: Vec<f32>,
    touches: [Vec<Option<Touch>>; 2],
    pinned: &'a [[f32; 2]],
    pins: Vec<[Option<Joint>; 2]>,
}

impl<'a> Grasps<'a> {
    pub(crate) fn new(
        body: &Body,
        worlds: Vec<Worlds>,
        poses: &[HumanPose],
        pinned: &'a [[f32; 2]],
    ) -> Self {
        let scale = body.scale();
        let clasp: Vec<f32> = worlds
            .iter()
            .map(|worlds| {
                let [left, right] = Side::BOTH.map(|side| worlds.position(side.hand()));
                1.0 - smoothstep(CLASPED, left.distance(right) / scale)
            })
            .collect();
        let touches = Side::BOTH.map(|side| {
            let touches = PARALLEL
                .grain(FRAMES_PER_WORKER)
                .collect(worlds.len(), |at| touched(body, &worlds[at], side));
            settled(&touches)
        });
        let pins = PARALLEL
            .grain(FRAMES_PER_WORKER)
            .collect(poses.len(), |at| {
                Side::BOTH.map(|side| {
                    let is_pinned = pinned[at][side as usize] > 0.0;
                    is_pinned.then(|| body.fk(&poses[at]).joint(side.hand()))
                })
            });
        Self {
            pins,
            clasp: box_mean(&clasp, SETTLING),
            worlds,
            touches,
            pinned,
        }
    }

    pub(crate) fn freedom(&self, bone: HumanBone, at: usize) -> f32 {
        Side::BOTH
            .into_iter()
            .find(|side| side.arm().chain().contains(&bone))
            .map_or(1.0, |side| 1.0 - self.pinned[at][side as usize])
    }

    pub(crate) fn restore(&self, score: &mut Score<'_>) {
        let body = score.body;
        score.each(|at, pose| {
            let after = body.fk(pose);
            let goals = Side::BOTH.map(|side| self.goal(&after, side, at));
            for (side, goal) in Side::BOTH.into_iter().zip(goals) {
                if let Some(goal) = goal {
                    let turn = Some(goal.rotation);
                    reach(body, pose, side.arm(), goal.position, turn, 1.0);
                }
            }
        });
    }

    fn goal(&self, after: &Worlds, side: Side, at: usize) -> Option<Joint> {
        let before = &self.worlds[at];
        let (hand, other) = (side.hand(), side.other().hand());
        let (was, now) = (before.joint(hand), after.joint(hand));
        let clasp = self.clasp[at];
        let touch = self.touches[side as usize][at];
        let pin = self.pins[at][side as usize];
        if clasp <= 0.0 && touch.is_none() && pin.is_none() {
            return None;
        }
        let turned = after.rotation(HumanBone::Hips) * before.rotation(HumanBone::Hips).inverse();
        let apart = turned * (was.position - before.position(other));
        let clasped = Joint {
            position: (now.position + after.position(other) + apart) * 0.5,
            rotation: now.rotation,
        };
        let mut goal = mixed(&now, &clasped, clasp);
        if let Some(Touch { bone, weight }) = touch {
            let carried = carried(&was, &before.joint(bone), &after.joint(bone));
            goal = mixed(&goal, &carried, weight);
        }
        Some(match pin {
            Some(pin) => mixed(&goal, &pin, self.pinned[at][side as usize]),
            None => goal,
        })
    }
}

fn mixed(from: &Joint, to: &Joint, share: f32) -> Joint {
    Joint {
        position: from.position.lerp(to.position, share),
        rotation: from.rotation.slerp(to.rotation, share),
    }
}

fn carried(hand: &Joint, old: &Joint, new: &Joint) -> Joint {
    Joint {
        position: new.point(old.local(hand.position)),
        rotation: (new.rotation * old.rotation.inverse() * hand.rotation).normalize(),
    }
}

fn settled(touches: &[Option<usize>]) -> Vec<Option<Touch>> {
    let count = touches.len();
    let mut settled = Vec::with_capacity(count);
    for span in touches.chunk_by(|one, other| one.is_some() == other.is_some()) {
        let mut times = [0usize; TOUCHED.len()];
        for part in span.iter().flatten() {
            times[*part] += 1;
        }
        let most = (0..times.len()).max_by_key(|part| times[*part]);
        let bone = most
            .filter(|part| times[*part] > 0)
            .map(|part| TOUCHED[part].0);
        let (start, end) = (settled.len(), settled.len() + span.len());
        settled.extend((start..end).map(|at| {
            let since = if start == 0 { EASING } else { at + 1 - start };
            let left = if end == count { EASING } else { end - at };
            Some(Touch {
                bone: bone?,
                weight: smoothstep((0.0, EASING as f32), since.min(left) as f32),
            })
        }));
    }
    settled
}

fn touched(body: &Body, worlds: &Worlds, side: Side) -> Option<usize> {
    let palm = worlds.position(side.hand());
    if !body.bulk().holds(worlds, palm, TOUCHING * body.scale()) {
        return None;
    }
    let distance = |part: usize| {
        let (from, to) = TOUCHED[part];
        closest_point_on_segment(palm, worlds.position(from), worlds.position(to))
            .point
            .distance_squared(palm)
    };
    (0..TOUCHED.len())
        .filter(|part| body.has(TOUCHED[*part].0))
        .min_by(|one, other| distance(*one).total_cmp(&distance(*other)))
}
