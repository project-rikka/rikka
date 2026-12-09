use animator_body::{HumanBone, HumanPose, Limb, Worlds};
use animator_solve::reach;
use rikka_model_core::glam::{Quat, Vec3};
use rikka_physics_tailor::Preset;
use rikka_test_property::{Property, Source};

use crate::support::SAMPLE;

const FRAMES: usize = 129;
const HELD_AWAY: usize = 24;
const DEEPEST: usize = FRAMES / 2;
const SLAB: f32 = 0.015;
const ALONG: f32 = 0.97;
const LEAST_ROOM: f32 = 0.04;
const PULLED_OUT: f32 = 0.01;
const BULK_PROBE: f32 = 0.001;
const JOLT_GROWTH: f32 = 1.5;
const SKIRT_HEIGHTS: std::ops::RangeInclusive<f32> = 0.4..=0.5;
const SKIRT_TURN: f32 = 0.35;

fn reaching(goal: Vec3, away: Vec3) -> Vec<HumanPose> {
    let body = &SAMPLE.body;
    let rest = *body.rest_pose();
    (0..FRAMES)
        .map(|frame| {
            let reaching = (DEEPEST - HELD_AWAY) as f32;
            let share = ((frame as f32 - DEEPEST as f32).abs() / reaching).min(1.0);
            let mut pose = rest;
            reach(
                body,
                &mut pose,
                Limb::LeftArm,
                goal.lerp(away, share),
                None,
                1.0,
            );
            pose
        })
        .collect()
}

fn hand(worlds: &Worlds) -> Vec3 {
    worlds.position(HumanBone::LeftHand)
}

fn hands(poses: &[HumanPose]) -> Vec<Vec3> {
    poses
        .iter()
        .map(|pose| hand(&SAMPLE.body.fk(pose)))
        .collect()
}

fn fitted(poses: &[HumanPose]) -> Vec<HumanPose> {
    let unfitted: Vec<(HumanPose, [bool; 2])> =
        poses.iter().map(|pose| (*pose, [false; 2])).collect();
    SAMPLE
        .physique
        .fit(&SAMPLE.body, 0, &unfitted, 0..poses.len())
}

fn bulk_depth(worlds: &Worlds) -> f32 {
    let at = hand(worlds);
    let step = BULK_PROBE * SAMPLE.body.scale();
    (1..)
        .map(|steps| steps as f32 * step)
        .take_while(|depth| SAMPLE.body.bulk().holds(worlds, at, -depth))
        .last()
        .unwrap_or(0.0)
}

fn jolt(poses: &[HumanPose]) -> f32 {
    hands(poses)
        .windows(3)
        .map(|three| (three[0] - 2.0 * three[1] + three[2]).length())
        .fold(0.0, f32::max)
}

struct Skirt {
    centre: Vec3,
    toward: Vec3,
    surface: f32,
    skin: f32,
}

impl Skirt {
    fn toward(height: f32, toward: Vec3) -> Self {
        let body = &SAMPLE.body;
        let hips = body.fk(body.rest_pose()).position(HumanBone::Hips);
        let skirt = SAMPLE
            .wearer
            .garments
            .iter()
            .find(|garment| garment.preset == Preset::Skirt)
            .expect("miku wears a skirt");
        let (low, high) = skirt
            .vertices
            .iter()
            .fold((f32::MAX, f32::MIN), |(low, high), vertex| {
                (low.min(vertex.rest.y), high.max(vertex.rest.y))
            });
        let centre = Vec3::new(hips.x, low + height * (high - low), hips.z);
        let slab = SLAB * body.scale();
        let radial = |points: &mut dyn Iterator<Item = Vec3>| -> Vec<f32> {
            points
                .filter(|point| (point.y - centre.y).abs() < slab)
                .filter(|point| (*point - centre).normalize().dot(toward) > ALONG)
                .map(|point| (point - centre).dot(toward))
                .collect()
        };
        let surface = radial(&mut skirt.vertices.iter().map(|vertex| vertex.rest))
            .into_iter()
            .fold(f32::MIN, f32::max);
        let skin = radial(&mut SAMPLE.wearer.body.vertices.iter().map(|vertex| vertex.rest))
            .into_iter()
            .filter(|radius| *radius < surface)
            .fold(0.0, f32::max);
        Self {
            centre,
            toward,
            surface,
            skin,
        }
    }

    fn room(&self) -> f32 {
        self.surface - self.skin
    }

    fn depth(&self, at: Vec3) -> f32 {
        self.surface - (at - self.centre).dot(self.toward)
    }
}

#[derive(Debug)]
enum Reach {
    IntoChest { offset: Vec3, leaving: f32 },
    IntoSkirt { height: f32, turn: f32, depth: f32 },
    Clear { turn: f32, distance: f32 },
}

fn reach_kind(source: &mut Source) -> Reach {
    let scale = SAMPLE.body.scale();
    let small = |source: &mut Source| source.float(-0.03..=0.03) * scale;
    match source.int(0..=2) {
        0 => Reach::IntoChest {
            offset: Vec3::new(small(source), small(source), small(source)),
            leaving: source.float(-0.5..=0.5),
        },
        1 => Reach::IntoSkirt {
            height: source.float(SKIRT_HEIGHTS),
            turn: source.float(-SKIRT_TURN..=SKIRT_TURN),
            depth: source.float(0.55..=0.9),
        },
        _ => Reach::Clear {
            turn: source.float(-0.5..=0.5),
            distance: source.float(0.35..=0.5) * scale,
        },
    }
}

fn front_turned(turn: f32) -> Vec3 {
    Quat::from_rotation_y(turn) * Vec3::new(0.6, 0.0, 0.8)
}

#[test]
fn fitting_clears_the_chest_and_skirt_and_leaves_clear_motion_alone() {
    let body = &SAMPLE.body;
    let scale = body.scale();
    let rest = body.fk(body.rest_pose());
    let chest = rest.position(HumanBone::UpperChest);
    Property::new().cases(12).check(reach_kind, |kind| {
        let before = match kind {
            Reach::IntoChest { offset, leaving } => {
                let goal = chest + offset;
                reaching(goal, goal + front_turned(leaving) * 0.55 * scale)
            }
            Reach::IntoSkirt {
                height,
                turn,
                depth,
            } => {
                let skirt = Skirt::toward(height, Quat::from_rotation_y(turn) * Vec3::X);
                let goal = skirt.centre + skirt.toward * (skirt.surface - depth * skirt.room());
                reaching(goal, goal + skirt.toward * 0.25 * scale)
            }
            Reach::Clear { turn, distance } => {
                let goal = chest + front_turned(turn) * distance;
                reaching(goal, goal + front_turned(turn) * 0.2 * scale)
            }
        };
        let after = fitted(&before);
        assert_eq!(
            after[0], before[0],
            "a hand far from the body is left alone"
        );
        match kind {
            Reach::IntoChest { .. } => {
                let now = body.fk(&after[DEEPEST]);
                let (was, is) = (bulk_depth(&body.fk(&before[DEEPEST])), bulk_depth(&now));
                assert!(
                    is <= (0.5 * was).max(PULLED_OUT * scale),
                    "the hand is drawn out of the chest: {is} deep, from {was}"
                );
                let facing = now.rotation(HumanBone::Hips) * Vec3::Z;
                assert!(
                    (hand(&now) - now.position(HumanBone::UpperChest)).dot(facing) > 0.0,
                    "the hand leaves through the front"
                );
            }
            Reach::IntoSkirt { height, turn, .. } => {
                let skirt = Skirt::toward(height, Quat::from_rotation_y(turn) * Vec3::X);
                if skirt.room() > LEAST_ROOM * scale {
                    let drawn = skirt.depth(hand(&body.fk(&after[DEEPEST])));
                    assert!(
                        drawn <= 0.5 * skirt.room(),
                        "the skirt draws the hand out to where it gives way: {drawn} of {}",
                        skirt.room()
                    );
                }
            }
            Reach::Clear { .. } => {
                assert_eq!(after, before, "a motion clear of the body is left alone");
            }
        }
        assert!(
            jolt(&after) <= JOLT_GROWTH * jolt(&before),
            "the correction eases in and out without a jolt: {} against {}",
            jolt(&after),
            jolt(&before)
        );
    });
}
