use rikka_pan::StereoMatrix;

use crate::quantum::{Glide, split};
use crate::voice::{Input, StereoPlacement};

#[derive(Clone, Debug)]
pub struct StereoVoice {
    phase: usize,
    started: bool,
    matrix: Glide<4>,
}

impl StereoVoice {
    #[must_use]
    pub fn new() -> StereoVoice {
        StereoVoice {
            phase: 0,
            started: false,
            matrix: Glide::SILENT,
        }
    }

    pub fn reset(&mut self) {
        *self = StereoVoice::new();
    }

    pub fn mix(&mut self, input: Input<'_>, output: &mut [f32], placement: &StereoPlacement) {
        let frames = input.check_output(output);
        let gain = placement.gain * placement.attenuation.gain(placement.distance);
        let target = StereoMatrix::balance(placement.pan, input.channels()).scaled(gain);
        let target = [
            target.left[0],
            target.left[1],
            target.right[0],
            target.right[1],
        ];
        let StereoVoice {
            phase,
            started,
            matrix,
        } = self;
        split(phase, frames, |segment| {
            if segment.begins_quantum() {
                matrix.retarget(target, !*started);
                *started = true;
            }
            for (frame, phase) in segment.frames() {
                let [ll, lr, rl, rr] = matrix.at(phase);
                let (left, right) = input.frame(frame);
                output[2 * frame] += ll * left + lr * right;
                output[2 * frame + 1] += rl * left + rr * right;
            }
        });
    }
}

impl Default for StereoVoice {
    fn default() -> StereoVoice {
        StereoVoice::new()
    }
}
