use animator_hold::{Hold, HoldTarget, Holder, Holds, Performer, Pinches, active_grabs};
use rikka_mmd::FRAMES_PER_SECOND;
use rikka_model_core::Instance;
use rikka_model_core::glam::Vec3;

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
    let grabs = active_grabs(seconds(3), &performers);
    assert_eq!(grabs.len(), 1);
    assert_eq!(grabs[0].grab.strength, 1.0);
    assert!(grabs[0].grab.point.distance(at) < 1.0e-4);
}
