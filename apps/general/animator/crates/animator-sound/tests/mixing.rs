use std::path::Path;

use animator_sound::{Arrangement, ClipEdge, Fade, FadeShape, amplitude};

use crate::support::{clip, one_track, placed};

#[test]
fn solo_and_mute_choose_audible_tracks() {
    let cases = [
        (
            "plain",
            [(false, false), (false, false), (false, false)],
            vec!["0", "1", "2"],
        ),
        (
            "muted",
            [(true, false), (false, false), (false, false)],
            vec!["1", "2"],
        ),
        (
            "solo",
            [(false, false), (false, true), (false, false)],
            vec!["1"],
        ),
        (
            "two solos",
            [(false, true), (false, true), (false, false)],
            vec!["0", "1"],
        ),
        (
            "muted solo",
            [(false, false), (true, true), (false, false)],
            vec![],
        ),
    ];
    for (case, states, expected) in cases {
        let mut arrangement = Arrangement::default();
        for (number, (muted, solo)) in states.into_iter().enumerate() {
            let track = arrangement.add_track(number.to_string());
            arrangement.set_muted(track, muted).expect("mutes");
            arrangement.set_solo(track, solo).expect("solos");
        }
        let audible: Vec<&str> = arrangement.audible().map(|track| track.name()).collect();
        assert_eq!(audible, expected, "{case}");
    }
}

#[test]
fn segments_cover_the_asked_range() {
    let (mut arrangement, track) = one_track();
    placed(&mut arrangement, track, clip("a", 1.0, 10.0, 2.0));
    placed(&mut arrangement, track, clip("b", 5.0, 0.0, 3.0));
    let held = arrangement.track(track).expect("track");
    let cases = [
        ("both", 2.0, 6.0, vec![(2.0, 3.0, 11.0), (5.0, 6.0, 0.0)]),
        ("gap", 3.0, 5.0, vec![]),
        ("before", 0.0, 1.0, vec![]),
        ("edge to edge", 1.0, 3.0, vec![(1.0, 3.0, 10.0)]),
        ("inside", 6.5, 7.0, vec![(6.5, 7.0, 1.5)]),
        ("past the end", 7.5, 20.0, vec![(7.5, 8.0, 2.5)]),
    ];
    for (case, start, end, expected) in cases {
        let found: Vec<(f64, f64, f64)> = held
            .segments(start, end)
            .map(|segment| (segment.start, segment.end, segment.source))
            .collect();
        assert_eq!(found, expected, "{case}");
    }
    assert_eq!(arrangement.end(), 8.0);
    let media: Vec<&Path> = arrangement.media().into_iter().collect();
    assert_eq!(
        media,
        [Path::new("/music/a.flac"), Path::new("/music/b.flac")]
    );
}

#[test]
fn clip_gain_follows_fades_at_edges() {
    let (mut arrangement, track) = one_track();
    let id = placed(
        &mut arrangement,
        track,
        clip("a", 1.0, 0.0, 2.0)
            .with_gain(6.0)
            .with_fade(ClipEdge::Start, Fade::new(0.5, FadeShape::Linear))
            .with_fade(ClipEdge::End, Fade::new(1.0, FadeShape::Linear)),
    );
    let (_, faded) = arrangement.clip(id).expect("clip");
    let level = amplitude(6.0);
    let cases = [
        (0.99, 0.0),
        (1.0, 0.0),
        (1.25, 0.5 * level),
        (1.5, level),
        (2.0, level),
        (2.5, 0.5 * level),
        (3.0, 0.0),
    ];
    for (time, gain) in cases {
        assert!(
            (faded.gain_at(time) - gain).abs() < 1e-5,
            "{time}: {}",
            faded.gain_at(time)
        );
    }
    let mut gains = [1.0f32; 48];
    faded.fill_gains(0.995, 16.0, &mut gains);
    for (index, gain) in gains.iter().enumerate() {
        let expected = faded.gain_at(0.995 + index as f64 / 16.0);
        assert!((gain - expected).abs() < 1e-6, "sample {index}");
    }
}

#[test]
fn amplitude_floors_to_silence() {
    assert_eq!(amplitude(-60.0), 0.0);
    assert!((amplitude(-6.0) - 0.501_187).abs() < 1e-5);
}
