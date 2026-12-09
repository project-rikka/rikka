use animator_sound::{ClipEdge, Fade, FadeShape};

use crate::support::{clip, one_track, placed};

#[test]
fn shapes_rise_from_silence_to_full() {
    let cases = [
        (FadeShape::Linear, 0.5),
        (FadeShape::EqualPower, std::f64::consts::FRAC_1_SQRT_2),
        (FadeShape::Logarithmic, 0.75),
        (FadeShape::Exponential, 0.25),
        (FadeShape::SCurve, 0.5),
    ];
    for (shape, half) in cases {
        assert_eq!(shape.rise(0.0), 0.0, "{shape:?}");
        assert!((shape.rise(1.0) - 1.0).abs() < 1e-12, "{shape:?}");
        assert!((shape.rise(0.5) - half).abs() < 1e-12, "{shape:?}");
        let samples: Vec<f64> = (0..=20)
            .map(|step| shape.rise(f64::from(step) / 20.0))
            .collect();
        assert!(
            samples.windows(2).all(|pair| pair[1] >= pair[0]),
            "{shape:?} rises monotonically"
        );
    }
}

#[test]
fn fades_clamp_to_the_clip() {
    let cases = [
        ("longer than clip", None, 15.0, 10.0),
        ("no room left", Some(10.0), 4.0, 0.0),
        ("shares the length", Some(6.0), 8.0, 4.0),
        ("negative", None, -1.0, 0.0),
    ];
    for (case, fade_in, fade_out, applied) in cases {
        let (mut arrangement, track) = one_track();
        let id = placed(&mut arrangement, track, clip("a", 0.0, 0.0, 10.0));
        if let Some(length) = fade_in {
            arrangement
                .set_fade(id, ClipEdge::Start, Fade::new(length, FadeShape::Linear))
                .expect("sets");
        }
        let fitted = arrangement
            .set_fade(
                id,
                ClipEdge::End,
                Fade::new(fade_out, FadeShape::EqualPower),
            )
            .expect("sets");
        assert_eq!(fitted.length, applied, "{case}");
        assert_eq!(fitted.shape, FadeShape::EqualPower, "{case}");
        let (_, faded) = arrangement.clip(id).expect("clip");
        assert!(
            faded.fade(ClipEdge::Start).length + faded.fade(ClipEdge::End).length <= faded.length(),
            "{case}"
        );
    }
}

#[test]
fn placed_fades_fit_inside_the_clip() {
    let (mut arrangement, track) = one_track();
    let id = placed(
        &mut arrangement,
        track,
        clip("a", 0.0, 0.0, 4.0)
            .with_fade(ClipEdge::Start, Fade::new(3.0, FadeShape::Linear))
            .with_fade(ClipEdge::End, Fade::new(3.0, FadeShape::Linear)),
    );
    let (_, faded) = arrangement.clip(id).expect("clip");
    assert_eq!(faded.fade(ClipEdge::Start).length, 3.0);
    assert_eq!(faded.fade(ClipEdge::End).length, 1.0);
}
