use std::sync::Arc;

use animator_cast::Clock;
use animator_motion::{CameraMotion, FollowKey};
use animator_prop::Anchor;
use animator_stage::Stage;
use rikka_physics_tailor::Quality;
use rikka_sync::Mutex;

fn head() -> Anchor {
    Anchor {
        figure: "A".to_owned(),
        bone: "頭".to_owned(),
    }
}

#[test]
fn a_chosen_follow_stays_unregistered_until_the_camera_reseats_from_its_keys() {
    let mut stage = Stage::new(Arc::new(Mutex::new(Clock::default())), false, Quality::Low);
    stage.follow_camera(true);
    stage.set_follow(Some(head()));
    assert_eq!(stage.current_follow(), Some(head()));

    let mut motion = CameraMotion::default();
    motion.follows_mut().insert(FollowKey {
        frame: 0,
        anchor: None,
    });
    stage.set_camera(Some(Arc::new(motion)));
    assert_eq!(stage.current_follow(), None);

    stage.set_follow(Some(head()));
    assert_eq!(stage.current_follow(), Some(head()));

    stage.follow_camera(false);
    assert_eq!(stage.current_follow(), None);
}
