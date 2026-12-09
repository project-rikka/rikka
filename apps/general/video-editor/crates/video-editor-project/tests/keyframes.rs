use crate::support::{close, near};
use rikka_keyframe::{Ease, Easing, Family};
use video_editor_project::{Handle, Incoming, Key, Outgoing, Preset, Scalar, Track};

fn key(at: i64, value: f32) -> Key<Scalar> {
    Key::new(at, value)
}

#[test]
fn bezier_speed_and_influence_define_cubic() {
    let cubed = Track::new([
        key(0, 0.0).with_outgoing(Outgoing::Bezier(Handle::new(0.0, 1.0 / 3.0))),
        key(30, 1.0).with_incoming(Incoming::Bezier(Handle::new(3.0 / 30.0, 1.0 / 3.0))),
    ]);
    let smooth = Track::new([
        key(0, 0.0).with_outgoing(Outgoing::Bezier(Handle::EASED)),
        key(30, 1.0).with_incoming(Incoming::Bezier(Handle::EASED)),
    ]);

    for step in 0..=30 {
        let progress = f64::from(step) / 30.0;
        let at = progress * 30.0;
        let cube = progress.powi(3) as f32;
        let step = (progress * progress * (3.0 - 2.0 * progress)) as f32;
        assert!(near(cubed.sample(at).expect("a value"), cube, 1e-5));
        assert!(near(smooth.sample(at).expect("a value"), step, 1e-5));
    }
}

#[test]
fn presets_follow_penner_curves() {
    for curve in Family::ALL {
        for ease in Ease::ALL {
            let easing = Easing::new(curve, ease);
            let track = Track::new([
                key(0, 10.0).with_outgoing(Outgoing::Preset(Preset::whole(easing))),
                key(20, 30.0),
            ]);
            for frame in 0..=20 {
                let progress = f64::from(frame) / 20.0;
                let expected = 10.0 + 20.0 * easing.at(progress) as f32;
                assert!(near(
                    track.sample(f64::from(frame)).expect("a value"),
                    expected,
                    1e-4
                ));
            }
            assert!(close(easing.at(0.0) as f32, 0.0) && close(easing.at(1.0) as f32, 1.0));
        }
    }
    let back = Easing::new(Family::Back, Ease::Out);
    assert!((0..100).any(|step| back.at(f64::from(step) / 100.0) > 1.0));
    let bounce = Easing::new(Family::Bounce, Ease::Out);
    assert!(close(bounce.at(1.0 / 2.75) as f32, 1.0));
}
