mod analyzer;
mod dynamics;
mod scope;

use std::f32::consts::TAU;

use rikka_audio_spectrum::Frame;

const RATE: u32 = 48_000;

fn tone(hertz: f32, amplitude: f32, phase: f32, frames: usize) -> impl Iterator<Item = f32> {
    (0..frames)
        .map(move |index| amplitude * (TAU * hertz * index as f32 / RATE as f32 + phase).sin())
}

fn both(samples: impl Iterator<Item = f32>) -> Vec<Frame> {
    samples.map(|sample| [sample, sample]).collect()
}
