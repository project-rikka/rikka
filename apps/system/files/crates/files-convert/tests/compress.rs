use std::path::Path;

use files_convert::{Compress, Compression, Scale, compress};
use files_vfs::Outcome;
use rikka_video::{AudioConfig, EncodeSpeed, EncoderBackend, EncoderConfig, VideoEncoder, probe};

use crate::support::names;

const WIDTH: u32 = 320;
const HEIGHT: u32 = 240;
const FPS: u32 = 10;
const FRAMES: u32 = 20;
const SAMPLE_RATE: u32 = 48_000;
const CHANNELS: u16 = 2;
const SUFFIX: &str = " (compressed)";
const NOT_SMALLER: &str = "no smaller";
const FINEST: u8 = 100;
const COARSEST: u8 = 1;

fn frame(index: u32) -> Vec<u8> {
    let mut pixels = Vec::with_capacity((WIDTH * HEIGHT * 4) as usize);
    for y in 0..HEIGHT {
        for x in 0..WIDTH {
            let moved = x + index * 4;
            pixels.extend([
                (moved % 256) as u8,
                ((y * 2 + index) % 256) as u8,
                ((moved ^ y) % 256) as u8,
                255,
            ]);
        }
    }
    pixels
}

fn tone(first: u32, frames: u32) -> Vec<f32> {
    (first..first + frames)
        .flat_map(|at| {
            let sample = (at as f32 / SAMPLE_RATE as f32 * 440.0 * std::f32::consts::TAU).sin();
            [sample * 0.4; CHANNELS as usize]
        })
        .collect()
}

fn record(path: &Path, quality: u8) {
    let config = EncoderConfig::new(WIDTH, HEIGHT)
        .frame_rate(FPS)
        .backend(EncoderBackend::Software)
        .speed(EncodeSpeed::Fastest)
        .quality(quality)
        .audio(AudioConfig::new(SAMPLE_RATE, CHANNELS));
    let mut encoder = VideoEncoder::new(None, path, config).expect("a software encoder");
    let per_frame = SAMPLE_RATE / FPS;
    for index in 0..FRAMES {
        encoder.push_frame(&frame(index)).expect("push frame");
        encoder
            .push_audio(&tone(index * per_frame, per_frame))
            .expect("push audio");
    }
    encoder.finish().expect("finish");
}

fn compressed(source: &Path, compression: Compression) -> Outcome {
    compress(Compress {
        sources: vec![source.to_path_buf()],
        compression,
        suffix: SUFFIX.to_owned(),
        not_smaller: NOT_SMALLER.to_owned(),
    })
    .wait()
}

fn has_sound(path: &Path) -> bool {
    rikka_audio_decode::read(path).probe().is_ok()
}

#[test]
fn compressed_videos_land_smaller_beside_their_source() {
    let shrunk = Compression {
        scale: Scale::ShortSide(120),
        sound: false,
        ..Compression::default()
    };
    for (compression, size, sound) in [
        (Compression::default(), (WIDTH, HEIGHT), true),
        (shrunk, (160, 120), false),
    ] {
        let folder = tempfile::tempdir().unwrap();
        let source = folder.path().join("clip.mov");
        record(&source, FINEST);

        let outcome = compressed(&source, compression);
        assert!(outcome.failures.is_empty(), "{:?}", outcome.failures);
        assert!(!outcome.cancelled);
        assert_eq!(
            names(folder.path()),
            ["clip (compressed).mp4", "clip.mov"],
            "{compression:?}"
        );

        let written = folder.path().join("clip (compressed).mp4");
        let original = source.metadata().unwrap().len();
        let smaller = written.metadata().unwrap().len();
        assert!(
            smaller < original,
            "{compression:?}: {smaller} >= {original}"
        );
        let info = probe(&written).expect("the compressed video probes");
        assert_eq!((info.width, info.height), size, "{compression:?}");
        assert_eq!(has_sound(&written), sound, "{compression:?}");
    }
}

#[test]
fn compression_that_grows_a_video_is_refused() {
    let folder = tempfile::tempdir().unwrap();
    let source = folder.path().join("clip.mp4");
    record(&source, COARSEST);

    let outcome = compressed(&source, Compression::default());

    assert_eq!(outcome.failures.len(), 1, "{:?}", outcome.failures);
    assert!(
        outcome.failures[0].error.to_string().contains(NOT_SMALLER),
        "{:?}",
        outcome.failures
    );
    assert_eq!(names(folder.path()), ["clip.mp4"]);
}
