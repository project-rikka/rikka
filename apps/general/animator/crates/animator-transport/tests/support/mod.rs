use std::path::{Path, PathBuf};
use std::sync::Arc;

use animator_sound::{Arrangement, Listening, SoundClip, TrackId};
use animator_transport::{MIX_RATE, Media, Mixer};
use rikka_audio_decode::{Sound, WavDepth, WavWriter};

pub(crate) const RATE: f64 = MIX_RATE as f64;

pub(crate) fn write_wav(
    folder: &Path,
    name: &str,
    rate: u32,
    channels: u16,
    samples: &[f32],
) -> PathBuf {
    let path = folder.join(name);
    let mut writer =
        WavWriter::create(&path, rate, channels, WavDepth::Float32).expect("a WAV file");
    writer.write(samples).expect("written samples");
    writer.finish().expect("a finished WAV file");
    path
}

pub(crate) fn constant(frames: usize, channels: u16, value: f32) -> Vec<f32> {
    vec![value; frames * usize::from(channels)]
}

pub(crate) fn sweep(frames: usize) -> Vec<f32> {
    (0..frames)
        .map(|frame| {
            let time = frame as f32 / MIX_RATE as f32;
            0.6 * (std::f32::consts::TAU * 330.0 * time).sin() * (1.0 + time).recip()
        })
        .collect()
}

pub(crate) struct Desk {
    pub(crate) arrangement: Arrangement,
    pub(crate) media: Vec<(PathBuf, Arc<Media>)>,
}

impl Desk {
    pub(crate) fn new() -> Self {
        Self {
            arrangement: Arrangement::default(),
            media: Vec::new(),
        }
    }

    pub(crate) fn source(&mut self, name: &str, channels: u16, samples: &[f32]) -> (PathBuf, f64) {
        let path = PathBuf::from(format!("/media/{name}.wav"));
        let media = Media::from_sound(Sound::from_samples(samples.to_vec(), channels, MIX_RATE))
            .expect("media");
        let length = media.frames() as f64 / RATE;
        self.media.push((path.clone(), Arc::new(media)));
        (path, length)
    }

    pub(crate) fn track_with(&mut self, name: &str, clip: SoundClip) -> TrackId {
        let track = self.arrangement.add_track(name);
        self.arrangement
            .place_clip(track, clip)
            .expect("the clip fits");
        track
    }

    pub(crate) fn mixer(&self) -> Mixer {
        let mut mixer = Mixer::new(None);
        mixer.set_arrangement(Arc::new(self.arrangement.clone()));
        for (path, media) in &self.media {
            mixer.add_media(path, Arc::clone(media));
        }
        mixer
    }

    pub(crate) fn render(&self, start: u64, frames: usize, listening: &dyn Listening) -> Vec<f32> {
        let mut out = vec![0.0; 2 * frames];
        self.mixer().render(start, listening, &mut out);
        out
    }
}

pub(crate) fn frame(out: &[f32], at: usize) -> (f32, f32) {
    (out[2 * at], out[2 * at + 1])
}

pub(crate) fn assert_close(found: f32, expected: f32, case: &str) {
    assert!(
        (found - expected).abs() < 1e-5,
        "{case}: {found} vs {expected}"
    );
}
