use std::collections::VecDeque;
use std::sync::Arc;

use rikka_audio_mix::{
    BufferedSource, MAX_CHANNELS, PlayParams, StreamShared, StreamSource, VoiceShared, VoiceSource,
};
use rikka_pan::{Channels, StereoMatrix};

use crate::support::{RATE, Rig, sound};

const BLOCK_FRAMES: usize = 480;
const BLOCKS: usize = 40;
const EXACT: f32 = 0.0;
const PHASE: f32 = 1e-4;

#[derive(Clone, Copy)]
struct Gains([f32; 5]);

impl Gains {
    fn target(volume: f32, pan: f32, mono: bool) -> Gains {
        let channels = match mono {
            true => Channels::Mono,
            false => Channels::Stereo,
        };
        let matrix = StereoMatrix::balance(pan, channels).scaled(volume);
        Gains([
            matrix.left[0],
            matrix.left[1],
            matrix.right[0],
            matrix.right[1],
            volume,
        ])
    }

    fn mix(&self, out: &mut [f32], source: &[f32]) {
        let [ll, lr, rl, rr, rest] = self.0;
        let (sources, outputs) = (source.len(), out.len());
        if outputs == 1 {
            let value = match sources {
                1 => source[0],
                _ => source.iter().sum::<f32>() / sources as f32,
            };
            out[0] += rest * value;
            return;
        }
        let mut folded = [0.0_f32; MAX_CHANNELS];
        match sources {
            1 => folded[..outputs].fill(source[0]),
            _ if sources == outputs => folded[..sources].copy_from_slice(source),
            _ => {
                for (index, value) in source.iter().enumerate() {
                    folded[index % outputs] += value;
                }
            }
        }
        if sources == 1 {
            out[0] += ll * folded[0];
            out[1] += rl * folded[0];
        } else {
            out[0] += ll * folded[0] + lr * folded[1];
            out[1] += rl * folded[0] + rr * folded[1];
        }
        for (out, value) in out[2..].iter_mut().zip(&folded[2..]) {
            *out += rest * value;
        }
    }
}

trait Frames {
    fn read(&mut self, step: f64, out: &mut [f32]) -> bool;
}

fn hermite(taps: [&[f32]; 4], t: f32, out: &mut [f32]) {
    let [xm1, x0, x1, x2] = taps;
    for (channel, value) in out.iter_mut().enumerate() {
        let c1 = 0.5 * (x1[channel] - xm1[channel]);
        let c2 = xm1[channel] - 2.5 * x0[channel] + 2.0 * x1[channel] - 0.5 * x2[channel];
        let c3 = 0.5 * (x2[channel] - xm1[channel]) + 1.5 * (x0[channel] - x1[channel]);
        *value = ((c3 * t + c2) * t + c1) * t + x0[channel];
    }
}

struct Buffered {
    samples: Vec<f32>,
    channels: usize,
    position: f64,
    looping: bool,
}

impl Frames for Buffered {
    fn read(&mut self, step: f64, out: &mut [f32]) -> bool {
        let frames = (self.samples.len() / self.channels) as i64;
        let length = frames as f64;
        if self.looping {
            while self.position >= length {
                self.position -= length;
            }
        } else if self.position >= length {
            return false;
        }
        let base = self.position.floor();
        let t = (self.position - base) as f32;
        let tap = |index: i64| {
            let index = match self.looping && index >= frames {
                true => index - frames,
                false => index,
            };
            let start = index.clamp(0, frames - 1) as usize * self.channels;
            &self.samples[start..start + self.channels]
        };
        let base = base as i64;
        hermite(
            [tap(base - 1), tap(base), tap(base + 1), tap(base + 2)],
            t,
            out,
        );
        self.position += step;
        true
    }
}

struct Stream {
    queue: VecDeque<f32>,
    channels: usize,
    history: [[f32; MAX_CHANNELS]; 4],
    head: usize,
    fraction: f64,
    primed: bool,
}

impl Stream {
    fn pop_into(&mut self, slot: usize) -> bool {
        if self.queue.len() < self.channels {
            return false;
        }
        for channel in 0..self.channels {
            self.history[slot][channel] = self.queue.pop_front().unwrap_or_default();
        }
        true
    }
}

impl Frames for Stream {
    fn read(&mut self, step: f64, out: &mut [f32]) -> bool {
        if !self.primed {
            self.history = [[0.0; MAX_CHANNELS]; 4];
            self.head = 0;
            for slot in 1..4 {
                if !self.pop_into(slot) {
                    return false;
                }
            }
            self.fraction = 0.0;
            self.primed = true;
        }
        while self.fraction >= 1.0 {
            let slot = self.head;
            self.head = (self.head + 1) & 3;
            if !self.pop_into(slot) {
                self.primed = false;
                return false;
            }
            self.fraction -= 1.0;
        }
        let channels = self.channels;
        let head = self.head;
        let taps = std::array::from_fn(|tap| &self.history[(head + tap) & 3][..channels]);
        hermite(taps, self.fraction as f32, out);
        self.fraction += step;
        true
    }
}

struct Reference<F> {
    frames: F,
    channels: usize,
    outputs: usize,
    step: f64,
    gains: Option<Gains>,
}

impl<F: Frames> Reference<F> {
    fn render(&mut self, volume: f32, pan: f32) -> Vec<f32> {
        let target = Gains::target(volume, pan, self.channels == 1);
        let mut gains = self.gains.unwrap_or(target);
        let ramp: [f32; 5] =
            std::array::from_fn(|at| (target.0[at] - gains.0[at]) * (1.0 / BLOCK_FRAMES as f32));
        let mut out = vec![0.0; BLOCK_FRAMES * self.outputs];
        let mut frame = [0.0; MAX_CHANNELS];
        for into in out.chunks_exact_mut(self.outputs) {
            if !self.frames.read(self.step, &mut frame[..self.channels]) {
                break;
            }
            for (gain, step) in gains.0.iter_mut().zip(ramp) {
                *gain += step;
            }
            gains.mix(into, &frame[..self.channels]);
        }
        self.gains = Some(target);
        for sample in &mut out {
            *sample = sample.clamp(-1.0, 1.0);
        }
        out
    }
}

fn assert_close(got: &[f32], want: &[f32], tolerance: f32, case: &str, block: usize) {
    for (index, (got, want)) in got.iter().zip(want).enumerate() {
        assert!(
            (got - want).abs() <= tolerance,
            "{case}, block {block}, sample {index}: {got} against {want}"
        );
    }
}

fn volume_at(block: usize) -> f32 {
    [0.5, 0.5, 0.9, 0.9, 0.1, 0.6][block % 6]
}

#[test]
fn block_mixing_matches_frame_by_frame_mixing() {
    let cases = [
        (
            "stereo at the output rate, looping",
            2,
            2,
            RATE,
            1.0,
            1000,
            true,
            EXACT,
        ),
        (
            "stereo at three quarters speed",
            2,
            2,
            RATE,
            0.75,
            3001,
            true,
            PHASE,
        ),
        (
            "mono resampled into stereo, looping",
            1,
            2,
            44_100,
            1.0,
            777,
            true,
            PHASE,
        ),
        (
            "six channels folded into stereo",
            6,
            2,
            RATE,
            1.0,
            5000,
            false,
            EXACT,
        ),
        (
            "stereo folded into mono",
            2,
            1,
            22_050,
            1.0,
            2500,
            false,
            PHASE,
        ),
        ("mono into four channels", 1, 4, RATE, 1.0, 900, true, EXACT),
    ];
    for (case, channels, outputs, rate, speed, frames, looping, tolerance) in cases {
        let made = sound(frames, channels, rate);
        let params = PlayParams::new()
            .volume(volume_at(0))
            .pan(0.3)
            .speed(speed)
            .looping(looping);
        let shared = Arc::new(VoiceShared::from(&params));
        let mut reference = Reference {
            frames: Buffered {
                samples: made.samples().to_vec(),
                channels: usize::from(channels),
                position: 0.0,
                looping,
            },
            channels: usize::from(channels),
            outputs,
            step: f64::from(speed) * f64::from(rate) / f64::from(RATE),
            gains: None,
        };
        let mut rig = Rig::new(outputs as u16, 1.0);
        rig.start(
            &shared,
            VoiceSource::Buffered(BufferedSource::new(made, &params)),
            rate,
        );
        let mut out = vec![0.0; BLOCK_FRAMES * outputs];
        for block in 0..BLOCKS {
            shared.set_volume(volume_at(block));
            out.fill(f32::NAN);
            rig.mixer.render(&mut out);
            let expected = reference.render(volume_at(block), 0.3);
            assert_close(&out, &expected, tolerance, case, block);
        }
    }
}

#[test]
fn streams_match_frame_by_frame_reading_through_underruns() {
    for (speed, tolerance) in [(1.0, EXACT), (0.6, PHASE), (1.7, PHASE)] {
        let channels = 2;
        let fed = sound(40_000, channels, RATE);
        let (mut feed, ring) = rikka_ring::channel::<f32>(1 << 16);
        let stream_shared = Arc::new(StreamShared::new(RATE, None).unwrap());
        let params = PlayParams::new().speed(speed);
        let shared = Arc::new(VoiceShared::from(&params));
        let mut rig = Rig::new(channels, 1.0);
        let source = StreamSource::fed(ring, Arc::clone(&stream_shared), usize::from(channels));
        rig.start(&shared, VoiceSource::Stream(Box::new(source)), RATE);
        let mut reference = Reference {
            frames: Stream {
                queue: VecDeque::new(),
                channels: usize::from(channels),
                history: [[0.0; MAX_CHANNELS]; 4],
                head: 0,
                fraction: 0.0,
                primed: false,
            },
            channels: usize::from(channels),
            outputs: usize::from(channels),
            step: f64::from(speed),
            gains: None,
        };
        let mut sent = 0;
        let mut out = vec![0.0; BLOCK_FRAMES * usize::from(channels)];
        for block in 0..BLOCKS {
            let chunk = match block % 7 {
                0 | 1 => 700,
                2 => 100,
                _ => 0,
            } * usize::from(channels);
            let chunk = &fed.samples()[sent..(sent + chunk).min(fed.samples().len())];
            sent += feed.push_slice(chunk);
            reference.frames.queue.extend(chunk);
            rig.mixer.render(&mut out);
            let expected = reference.render(1.0, 0.0);
            assert_close(&out, &expected, tolerance, "stream", block);
        }
        assert!(
            stream_shared.underruns() > 0,
            "the schedule starves the stream"
        );
    }
}
