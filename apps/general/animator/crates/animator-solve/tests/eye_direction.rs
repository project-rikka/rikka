use animator_body::{Body, Side};
use animator_solve::EyeDirection;
use rikka_model_core::glam::Vec3;

use crate::support::{BODY, rest};

const AIM_MISS: f32 = 0.05;

#[test]
fn eyes_look_exactly_at_targets_within_reach() {
    let body: &Body = &BODY;
    let pose = rest();
    let standing = body.fk(&pose);
    let aims = [
        Vec3::new(0.05, 0.02, 1.0),
        Vec3::new(-0.4, 0.0, 1.0),
        Vec3::new(0.0, 0.3, 1.0),
        Vec3::new(0.45, -0.35, 1.0),
        Vec3::new(-0.45, 0.4, 1.0),
    ];
    for eye in Side::BOTH {
        let from = standing.position(eye.eye());
        for aim in aims {
            let target = from + aim;
            let eye_direction =
                EyeDirection::aim(body, &standing, eye, target, false).expect("miku has eyes");
            let mut looking = pose;
            eye_direction.apply(&mut looking, eye, false);
            let worlds = body.fk(&looking);
            let ahead = worlds.rotation(eye.eye()) * Vec3::Z;
            let miss = ahead.angle_between(target - worlds.position(eye.eye()));
            assert!(
                miss.to_degrees() < AIM_MISS,
                "the {eye:?} eye misses {aim} by {} degrees",
                miss.to_degrees()
            );
        }
    }
}
