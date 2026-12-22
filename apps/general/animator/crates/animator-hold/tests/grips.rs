use animator_body::Side;
use animator_hold::{Grip, Hold, HoldTarget, Holder, Holds, Performer, Pinches, handling};
use rikka_mmd::FRAMES_PER_SECOND;
use rikka_model_core::Instance;
use rikka_model_core::glam::Vec3;
use rikka_physics_tailor::Arm;

use crate::support::{Sample, miku, standing};

const REACH: f32 = 0.05;

fn hem(sample: &Sample) -> Vec3 {
    sample
        .cloth_asset
        .pieces
        .iter()
        .flat_map(|piece| piece.particles.iter())
        .filter(|particle| !particle.pinned)
        .max_by(|one, two| one.reach.total_cmp(&two.reach))
        .map(|particle| particle.rest)
        .expect("the sample wears loose cloth")
}

fn performer<'a>(
    sample: &'a Sample,
    key: u64,
    instance: &'a Instance,
    holds: Option<&'a Holds>,
) -> Performer<'a> {
    Performer {
        key,
        name: "Miku",
        instance,
        pinches: Pinches::new(Some(&sample.body), &sample.model),
        holds,
        cloth_asset: Some(&sample.cloth_asset),
    }
}

fn seconds(frame: u32) -> f32 {
    frame as f32 / FRAMES_PER_SECOND
}

#[test]
fn pin_grips_at_bone_offset() {
    let sample = miku();
    let instance = standing(sample);
    let at = Vec3::new(0.0, 0.5, 0.3);
    let mut holds = Holds::default();
    holds.lay(Hold {
        ease: 0,
        ..Hold::new(
            Holder::Pin { node: 0, at },
            HoldTarget {
                figure: None,
                at: hem(sample),
                reach: REACH,
            },
            0,
        )
    });
    let performers = [performer(sample, 7, &instance, Some(&holds))];
    let handling = handling(seconds(3), &performers);
    let [grab] = &handling[0].grabs[..] else {
        panic!("the pin grabs once");
    };
    assert_eq!(grab.strength, 1.0);
    assert!(grab.point.distance(at) < 1.0e-4);
    assert!(handling[0].touches.is_empty() && handling[0].fastenings.is_empty());
}

#[test]
fn touching_hand_drags_cloth_without_grabbing_it() {
    let sample = miku();
    let instance = standing(sample);
    let mut holds = Holds::default();
    holds.lay(Hold {
        ease: 0,
        grip: Grip::Touch,
        ..Hold::new(
            Holder::Hand(Side::Left),
            HoldTarget {
                figure: None,
                at: hem(sample),
                reach: REACH,
            },
            0,
        )
    });
    let handling = handling(seconds(3), &[performer(sample, 7, &instance, Some(&holds))]);
    assert!(handling[0].grabs.is_empty());
    let [touch] = handling[0].touches[..] else {
        panic!("the left arm touches once");
    };
    assert_eq!((touch.arm, touch.grip), (Arm::Left, 1.0));
    assert_eq!(holds.closing(Side::Left, 3.0), 0.0);
}

#[test]
fn loosening_hold_eases_seams_of_the_held_garment() {
    let sample = miku();
    let instance = standing(sample);
    let mut holds = Holds::default();
    let ease = 10;
    let until = 40;
    let id = holds.lay(Hold {
        ease,
        until: Some(until),
        ..Hold::new(
            Holder::Hand(Side::Right),
            HoldTarget {
                figure: None,
                at: hem(sample),
                reach: REACH,
            },
            20,
        )
    });
    holds.set_loosens(id, true);
    let held = |frame: u32| {
        let handling = handling(
            seconds(frame),
            &[performer(sample, 7, &instance, Some(&holds))],
        );
        handling[0].fastenings.first().copied()
    };
    assert_eq!(held(5), None);
    let halfway = held(15).expect("the seams ease open").hold;
    assert!((0.1..0.9).contains(&halfway), "{halfway}");
    let open = held(25).expect("the seams are open");
    assert_eq!(open.hold, 0.0);
    let owner = sample.cloth_asset.pick(hem(sample), REACH).expect("cloth");
    assert_eq!(open.piece, sample.cloth_asset.pieces[owner.piece].key);
    assert_eq!(held(until), None);
}
