use std::f32::consts::FRAC_1_SQRT_2;

use animator_sound::{
    ClipEdge, Fade, FadeShape, Placement, PoseTrack, Poses, SoundClip, SoundKey, SoundSetting,
    Source,
};
use rikka_mmd::VmdCurve;
use rikka_model_core::glam::{Mat4, Quat, Vec3};

use crate::support::{Desk, RATE, assert_close, constant, frame, sweep};

fn still() -> Poses {
    Poses::new(0.0, Mat4::IDENTITY)
}

fn at(time: f64) -> usize {
    (time * RATE).round() as usize
}

#[test]
fn clips_sound_where_placed_with_fades() {
    let mut desk = Desk::new();
    let (tone, tone_length) = desk.source("tone", 1, &constant(48_000, 1, 0.5));
    let (swept, swept_length) = desk.source("sweep", 1, &sweep(48_000));
    let music = desk.track_with(
        "Music",
        SoundClip::new(&tone, tone_length)
            .with_start(0.5)
            .with_source(0.0, 0.5)
            .with_fade(ClipEdge::Start, Fade::new(0.1, FadeShape::Linear)),
    );
    desk.arrangement
        .place_clip(
            music,
            SoundClip::new(&swept, swept_length)
                .with_start(1.2)
                .with_source(0.25, 0.3),
        )
        .expect("the clip fits");
    let out = desk.render(0, at(1.6), &still());
    let swept_samples = sweep(48_000);
    let cases = [
        ("before", at(0.5) - 1, 0.0),
        ("fading in", at(0.55), 0.5 * 0.5 * FRAC_1_SQRT_2),
        ("held", at(0.75), 0.5 * FRAC_1_SQRT_2),
        ("ended", at(1.0), 0.0),
        ("gap", at(1.1), 0.0),
        (
            "source in",
            at(1.3),
            swept_samples[at(0.35)] * FRAC_1_SQRT_2,
        ),
        ("after", at(1.55), 0.0),
    ];
    for (case, index, expected) in cases {
        let (left, right) = frame(&out, index);
        assert_close(left, expected, case);
        assert_close(right, expected, case);
    }
}

#[test]
fn solo_and_mute_choose_what_sounds() {
    let cases = [
        ("both", [(false, false), (false, false)], 0.75),
        ("first muted", [(true, false), (false, false)], 0.5),
        ("first solo", [(false, true), (false, false)], 0.25),
        ("muted solo", [(true, true), (false, false)], 0.0),
    ];
    for (case, states, expected) in cases {
        let mut desk = Desk::new();
        let levels = [0.25, 0.5];
        for (number, ((muted, solo), level)) in states.into_iter().zip(levels).enumerate() {
            let (path, length) = desk.source(&number.to_string(), 1, &constant(4800, 1, level));
            let track = desk.track_with(&number.to_string(), SoundClip::new(path, length));
            desk.arrangement.set_muted(track, muted).expect("mutes");
            desk.arrangement.set_solo(track, solo).expect("solos");
        }
        let out = desk.render(0, 1024, &still());
        let (left, _) = frame(&out, 600);
        assert_close(left, expected * FRAC_1_SQRT_2, case);
    }
}

#[test]
fn stereo_tracks_pan_and_attenuate() {
    let cases = [
        ("hard left", -1.0, 0.0, 1.0, (0.5, 0.0)),
        ("half volume", -1.0, -6.020_6, 1.0, (0.25, 0.0)),
        ("hard right", 1.0, 0.0, 1.0, (0.0, 0.5)),
        ("three metres", 1.0, 0.0, 3.0, (0.0, 0.5 / 3.0)),
    ];
    for (case, pan, volume, distance, (left, right)) in cases {
        let mut desk = Desk::new();
        let (path, length) = desk.source("tone", 1, &constant(4800, 1, 0.5));
        let track = desk.track_with("Music", SoundClip::new(path, length));
        let levels = &mut desk
            .arrangement
            .automation_mut(track)
            .expect("track")
            .levels;
        levels.pan = pan;
        levels.volume = volume;
        levels.distance = distance;
        let out = desk.render(0, 1024, &still());
        let (found_left, found_right) = frame(&out, 700);
        assert_close(found_left, left, case);
        assert_close(found_right, right, case);
    }
}

#[test]
fn spatial_tracks_attenuate_and_follow_listener() {
    let turned = Mat4::from_quat(Quat::from_rotation_y(std::f32::consts::FRAC_PI_2)).inverse();
    let cases = [
        (
            "one metre ahead",
            Vec3::new(0.0, 0.0, -1.0),
            Mat4::IDENTITY,
            (FRAC_1_SQRT_2, FRAC_1_SQRT_2),
        ),
        (
            "four metres ahead",
            Vec3::new(0.0, 0.0, -4.0),
            Mat4::IDENTITY,
            (0.25 * FRAC_1_SQRT_2, 0.25 * FRAC_1_SQRT_2),
        ),
        (
            "two metres right",
            Vec3::new(2.0, 0.0, 0.0),
            Mat4::IDENTITY,
            (0.0, 0.5),
        ),
        (
            "listener turned left",
            Vec3::new(0.0, 0.0, -2.0),
            turned,
            (0.0, 0.5),
        ),
    ];
    for (case, position, view, (left, right)) in cases {
        let mut desk = Desk::new();
        let (path, length) = desk.source("tone", 1, &constant(4800, 1, 1.0));
        let track = desk.track_with("Voice", SoundClip::new(path, length));
        desk.arrangement
            .set_placement(track, Placement::default().to_spatial(Source::Free))
            .expect("places");
        let levels = &mut desk
            .arrangement
            .automation_mut(track)
            .expect("track")
            .levels;
        levels.x = position.x;
        levels.y = position.y;
        levels.z = position.z;
        let out = desk.render(0, 1024, &Poses::new(0.0, view));
        let (found_left, found_right) = frame(&out, 700);
        assert_close(found_left, left, case);
        assert_close(found_right, right, case);
    }
}

fn busy_desk() -> (Desk, PoseTrack) {
    let mut desk = Desk::new();
    let stereo: Vec<f32> = sweep(60_000)
        .chunks(1)
        .flat_map(|sample| [sample[0], -0.5 * sample[0]])
        .collect();
    let (wide, wide_length) = desk.source("wide", 2, &stereo);
    let (voice, voice_length) = desk.source("voice", 1, &sweep(40_000));
    let music = desk.track_with(
        "Music",
        SoundClip::new(&wide, wide_length)
            .with_start(0.01)
            .with_fade(ClipEdge::Start, Fade::new(0.2, FadeShape::EqualPower))
            .with_fade(ClipEdge::End, Fade::new(0.3, FadeShape::SCurve)),
    );
    let speaking = desk.track_with(
        "Voice",
        SoundClip::new(&voice, voice_length).with_start(0.123),
    );
    let keys = [
        (music, SoundSetting::Volume, 0, -12.0),
        (music, SoundSetting::Volume, 20, 3.0),
        (music, SoundSetting::Pan, 0, -0.8),
        (music, SoundSetting::Pan, 30, 0.6),
        (speaking, SoundSetting::X, 0, -3.0),
        (speaking, SoundSetting::X, 30, 3.0),
    ];
    for (track, setting, frame, value) in keys {
        desk.arrangement
            .automation_mut(track)
            .expect("track")
            .tracks_mut()
            .insert(SoundKey {
                setting,
                frame,
                value,
                curve: VmdCurve::LINEAR,
            });
    }
    desk.arrangement
        .set_placement(speaking, Placement::default().to_spatial(Source::Free))
        .expect("places");
    desk.arrangement
        .automation_mut(speaking)
        .expect("track")
        .levels
        .z = -2.0;
    let mut poses = PoseTrack::new();
    for step in 0..12 {
        let time = f64::from(step) * 0.1;
        let eye = Vec3::new(0.0, 0.0, step as f32 * 0.2);
        poses.push(Poses::new(time, Mat4::from_translation(eye).inverse()));
    }
    (desk, poses)
}

#[test]
fn any_split_of_calls_renders_identically() {
    let (desk, poses) = busy_desk();
    let frames = at(1.2);
    for start in [0, 1000] {
        let whole = desk.render(start, frames, &poses);
        for pattern in [&[1024][..], &[1, 127, 128, 129, 1000, 7, 4096], &[333]] {
            let mut mixer = desk.mixer();
            let mut split = vec![0.0; 2 * frames];
            let mut done = 0;
            for length in pattern.iter().cycle() {
                if done == frames {
                    break;
                }
                let length = (*length).min(frames - done);
                mixer.render(
                    start + done as u64,
                    &poses,
                    &mut split[2 * done..2 * (done + length)],
                );
                done += length;
            }
            let differing = whole
                .iter()
                .zip(&split)
                .position(|(one, two)| one.to_bits() != two.to_bits());
            assert_eq!(differing, None, "start {start}, pattern {pattern:?}");
        }
    }
}

#[test]
fn rendering_again_after_a_jump_starts_fresh() {
    let (desk, poses) = busy_desk();
    let fresh = desk.render(0, 20_000, &poses);
    let mut mixer = desk.mixer();
    let mut scratch = vec![0.0; 2 * 5_000];
    mixer.render(7_000, &poses, &mut scratch);
    let mut again = vec![0.0; 2 * 20_000];
    mixer.render(0, &poses, &mut again);
    assert!(
        fresh
            .iter()
            .zip(&again)
            .all(|(one, two)| one.to_bits() == two.to_bits())
    );
}
