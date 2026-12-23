use animator_body::HumanBone;
use animator_motion::{Gaze, GazeMode, Part, PartKey, PartValues, Tag, Take};
use animator_refine::{Dial, Recipe, Request};
use rikka_model_core::glam::Vec3;

use crate::support::{BODY, dance, miku};

const BREATHLESS: f32 = 0.01;

fn request(recipe: &Recipe) -> Request<'_> {
    Request {
        recipe,
        measured: false,
        proceed: &|_| true,
    }
}

fn hands(take: &Take) -> Vec<Vec3> {
    (0..=take.last_frame())
        .map(|frame| {
            let sample = take.sample(frame as f32, BODY.rest_pose());
            let pose = sample.reached(&BODY, || Vec3::Z);
            BODY.fk(&pose).position(HumanBone::LeftHand)
        })
        .collect()
}

#[test]
fn refining_rewrites_the_body_and_leaves_the_rest() {
    let mut take = Take::from_vmd(miku(true), dance());
    let human = take.human.as_mut().expect("the dance moves the body");
    human.settings.blink = true;
    human.insert(PartKey {
        part: Part::Gaze,
        frame: 10,
        tag: Tag::Smooth,
        values: PartValues::Gaze {
            eyes: vec![0.0; 4],
            gaze: Gaze {
                mode: GazeMode::Camera,
                ..Gaze::default()
            },
        },
        slopes: None,
    });
    let refined = take
        .refined(&BODY, None, request(&Recipe::default()))
        .expect("a human motion")
        .take;
    let (was, is) = (
        take.human.as_ref().expect("human"),
        refined.human.as_ref().expect("human"),
    );
    assert!(!refined.moves_like(&take));
    assert_eq!(is.settings, was.settings);
    assert_eq!(is.parts().keys(&Part::Gaze), was.parts().keys(&Part::Gaze));
    assert_eq!(refined.morphs, take.morphs);
    assert_eq!(refined.bones, take.bones);
    assert!(refined.moving_like(&take).moves_like(&take));
}

#[test]
fn keys_play_what_was_refined() {
    let take = Take::from_vmd(miku(true), dance());
    let still = Recipe::neutral().with(Dial::Breath, f32::MIN_POSITIVE);
    let refined = take
        .refined(&BODY, None, request(&still))
        .expect("a human motion")
        .take;
    for (frame, (was, is)) in hands(&take).iter().zip(hands(&refined)).enumerate() {
        let missed = was.distance(is);
        assert!(missed < BREATHLESS, "frame {frame} is missed by {missed}");
    }
}
