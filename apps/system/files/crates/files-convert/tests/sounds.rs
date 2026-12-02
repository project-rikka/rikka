use std::path::Path;

use files_convert::{Request, SoundFormat, Target, Tuning, convert};
use rikka_audio_decode::{WavDepth, WavWriter};

use crate::support::names;

const RATE: u32 = 44_100;

fn take(path: &Path, seconds: u32) {
    let mut writer = WavWriter::create(path, RATE, 2, WavDepth::Pcm24).expect("create wav");
    let samples: Vec<f32> = (0..RATE * seconds)
        .flat_map(|frame| {
            let at = frame as f32 / RATE as f32;
            let sample = (at * 330.0 * std::f32::consts::TAU).sin() * 0.4;
            [sample, sample]
        })
        .collect();
    writer.write(&samples).expect("write samples");
    writer.finish().expect("finish wav");
}

#[test]
fn cancelled_conversion_leaves_no_files() {
    let folder = tempfile::tempdir().unwrap();
    let source = folder.path().join("long.wav");
    take(&source, 20);

    let job = convert(Request {
        sources: vec![source.clone()],
        target: Target::Sound(SoundFormat::Flac),
        tuning: Tuning::default(),
        suffix: String::new(),
    });
    job.cancel();
    let outcome = job.wait();

    assert!(outcome.failures.is_empty(), "{:?}", outcome.failures);
    let left = names(folder.path());
    if outcome.cancelled {
        assert_eq!(left, ["long.wav"]);
    } else {
        assert_eq!(left, ["long.flac", "long.wav"]);
    }
}
