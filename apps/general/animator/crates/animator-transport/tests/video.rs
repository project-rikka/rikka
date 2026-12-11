use std::path::{Path, PathBuf};

use animator_transport::{Error, MIX_RATE, Media, MediaCache, probe};
use rikka_video::{
    AudioCodec, AudioConfig, EncodeSpeed, EncoderBackend, EncoderConfig, VideoEncoder,
};

const WIDTH: u32 = 64;
const HEIGHT: u32 = 48;
const FPS: u32 = 10;
const FRAMES: u32 = 20;
const SOUND_RATE: u32 = 44_100;
const LOUDNESS: f32 = 0.4;
const PITCH: f32 = 440.0;
const SECONDS: f64 = FRAMES as f64 / FPS as f64;
const LENGTH_SLACK: f64 = 0.1;

fn video(folder: &Path, name: &str, sound: Option<u16>) -> Option<PathBuf> {
    let path = folder.join(name);
    let mut config = EncoderConfig::new(WIDTH, HEIGHT)
        .frame_rate(FPS)
        .backend(EncoderBackend::Software)
        .speed(EncodeSpeed::Fastest);
    if let Some(channels) = sound {
        config = config.audio(AudioConfig::new(SOUND_RATE, channels).codec(AudioCodec::Aac));
    }
    let Ok(mut encoder) = VideoEncoder::new(None, &path, config)
        .inspect_err(|error| eprintln!("skipping: nothing can encode {name} here ({error})"))
    else {
        return None;
    };
    let per_frame = SOUND_RATE / FPS;
    for index in 0..FRAMES {
        encoder
            .push_frame(&[90, 120, 150, 255].repeat((WIDTH * HEIGHT) as usize))
            .expect("a pushed frame");
        if let Some(channels) = sound {
            let samples: Vec<f32> = (index * per_frame..(index + 1) * per_frame)
                .flat_map(|frame| {
                    let time = frame as f32 / SOUND_RATE as f32;
                    let sample = (time * PITCH * std::f32::consts::TAU).sin() * LOUDNESS;
                    std::iter::repeat_n(sample, usize::from(channels))
                })
                .collect();
            encoder.push_audio(&samples).expect("pushed sound");
        }
    }
    encoder.finish().expect("a finished video");
    Some(path)
}

#[test]
fn a_video_lends_its_sound_track_to_a_clip() {
    let folder = tempfile::tempdir().expect("a folder");
    for (name, channels) in [("clip.mp4", 2), ("clip.mkv", 1), ("clip.mov", 2)] {
        let Some(path) = video(folder.path(), name, Some(channels)) else {
            continue;
        };
        let probed = probe(&path).unwrap_or_else(|error| panic!("{name} probes: {error}"));
        assert_eq!(probed.channels, channels, "{name} keeps its channels");
        assert!(
            (probed.length - SECONDS).abs() < LENGTH_SLACK,
            "{name} lasts {SECONDS} s, not {} s",
            probed.length
        );
        let media = Media::decode(&path).unwrap_or_else(|error| panic!("{name} decodes: {error}"));
        assert_eq!(media.channels(), channels);
        let seconds = media.frames() as f64 / f64::from(MIX_RATE);
        assert!(
            (seconds - SECONDS).abs() < LENGTH_SLACK,
            "{name} decodes {seconds} s at the mix rate"
        );
        let samples = media.samples();
        let middle = &samples[samples.len() / 3..samples.len() * 2 / 3];
        let peak = middle
            .iter()
            .fold(0.0_f32, |peak, sample| peak.max(sample.abs()));
        assert!(
            (peak - LOUDNESS).abs() < 0.1,
            "{name} carries its tone (peak {peak})"
        );
    }
}

#[test]
fn a_silent_video_is_refused_as_holding_no_sound() {
    let folder = tempfile::tempdir().expect("a folder");
    let Some(path) = video(folder.path(), "silent.mp4", None) else {
        return;
    };
    assert!(matches!(probe(&path), Err(Error::NoSound)));
    assert!(matches!(Media::decode(&path), Err(Error::NoSound)));
    let cache = MediaCache::new(usize::MAX).expect("a cache");
    let refusal = cache.wait(&path).expect_err("a silent video is refused");
    assert_eq!(*refusal, *Error::NoSound.to_string());
}
