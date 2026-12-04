use std::fmt;

use glam::Vec3;
use rikka_pan::StereoMatrix;

use crate::binaural::{Binaural, Block};
use crate::direction::Direction;
use crate::hrtf::Hrtf;
use crate::quantum::{Glide, QUANTUM, Segment, crossfade, split};
use crate::voice::{Input, Panning, SpatialPlacement};

pub struct SpatialVoice {
    phase: usize,
    started: bool,
    panning: Panning,
    leaving: Option<Panning>,
    speakers: Glide<2>,
    level: Glide<1>,
    binaural: Option<Binaural>,
}

struct Targets {
    direction: Vec3,
    speakers: [f32; 2],
    level: f32,
    panning: Panning,
}

impl SpatialVoice {
    #[must_use]
    pub fn new(hrtf: Option<Hrtf>) -> SpatialVoice {
        SpatialVoice {
            phase: 0,
            started: false,
            panning: Panning::EqualPower,
            leaving: None,
            speakers: Glide::SILENT,
            level: Glide::SILENT,
            binaural: hrtf.map(Binaural::new),
        }
    }

    pub fn reset(&mut self) {
        self.phase = 0;
        self.started = false;
        self.leaving = None;
        if let Some(binaural) = &mut self.binaural {
            binaural.reset();
        }
    }

    pub fn mix(&mut self, input: Input<'_>, output: &mut [f32], placement: &SpatialPlacement) {
        let frames = input.check_output(output);
        let targets = self.targets(placement);
        let mut phase = self.phase;
        split(&mut phase, frames, |segment| {
            if segment.begins_quantum() {
                self.begin(&targets);
            }
            self.render(input, segment, output);
        });
        self.phase = phase;
    }

    fn targets(&self, placement: &SpatialPlacement) -> Targets {
        let level = placement.gain * placement.attenuation.gain(placement.position.length());
        let speakers =
            StereoMatrix::equal_power(Direction::of(placement.position).azimuth).scaled(level);
        Targets {
            direction: placement.position.try_normalize().unwrap_or(Vec3::NEG_Z),
            speakers: [speakers.left[0], speakers.right[0]],
            level,
            panning: match self.binaural {
                Some(_) => placement.panning,
                None => Panning::EqualPower,
            },
        }
    }

    fn begin(&mut self, targets: &Targets) {
        let snap = !self.started;
        self.leaving = (!snap && targets.panning != self.panning).then_some(self.panning);
        self.panning = targets.panning;
        self.speakers.retarget(targets.speakers, snap);
        self.level.retarget([targets.level], snap);
        if let Some(binaural) = &mut self.binaural {
            let active = self.panning == Panning::Hrtf || self.leaving == Some(Panning::Hrtf);
            binaural.begin(targets.direction, active);
        }
        self.started = true;
    }

    fn render(&mut self, input: Input<'_>, segment: Segment, output: &mut [f32]) {
        let mut mono = [0.0; QUANTUM];
        for ((frame, _), sample) in segment.frames().zip(&mut mono) {
            *sample = input.mono(frame);
        }
        if let Some(binaural) = &mut self.binaural {
            binaural.feed(segment.phase, &mono[..segment.len]);
        }
        let mut arriving: Block = [[0.0; QUANTUM]; 2];
        self.render_panning(self.panning, &mono, segment, &mut arriving);
        let mut leaving: Block = [[0.0; QUANTUM]; 2];
        if let Some(panning) = self.leaving {
            self.render_panning(panning, &mono, segment, &mut leaving);
        }
        for (offset, (frame, phase)) in segment.frames().enumerate() {
            for ear in 0..2 {
                let sample = match self.leaving {
                    Some(_) => crossfade(leaving[ear][offset], arriving[ear][offset], phase),
                    None => arriving[ear][offset],
                };
                output[2 * frame + ear] += sample;
            }
        }
    }

    fn render_panning(
        &self,
        panning: Panning,
        mono: &[f32; QUANTUM],
        segment: Segment,
        block: &mut Block,
    ) {
        match (panning, &self.binaural) {
            (Panning::Hrtf, Some(binaural)) => {
                binaural.render(segment.phase, segment.len, block);
                for (offset, (_, phase)) in segment.frames().enumerate() {
                    let [level] = self.level.at(phase);
                    block[0][offset] *= level;
                    block[1][offset] *= level;
                }
            }
            _ => {
                for (offset, (_, phase)) in segment.frames().enumerate() {
                    let [left, right] = self.speakers.at(phase);
                    block[0][offset] = mono[offset] * left;
                    block[1][offset] = mono[offset] * right;
                }
            }
        }
    }
}

impl fmt::Debug for SpatialVoice {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("SpatialVoice")
            .field("panning", &self.panning)
            .field("binaural", &self.binaural.is_some())
            .finish_non_exhaustive()
    }
}
