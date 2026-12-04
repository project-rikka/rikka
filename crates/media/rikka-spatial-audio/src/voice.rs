use glam::Vec3;
use rikka_pan::Channels;

use crate::attenuation::Attenuation;

#[derive(Clone, Copy, Debug)]
pub enum Input<'a> {
    Mono(&'a [f32]),
    Stereo(&'a [f32]),
}

impl Input<'_> {
    #[must_use]
    pub fn frames(&self) -> usize {
        match self {
            Input::Mono(samples) => samples.len(),
            Input::Stereo(samples) => samples.len() / 2,
        }
    }

    #[must_use]
    pub fn channels(&self) -> Channels {
        match self {
            Input::Mono(_) => Channels::Mono,
            Input::Stereo(_) => Channels::Stereo,
        }
    }

    pub(crate) fn frame(&self, index: usize) -> (f32, f32) {
        match self {
            Input::Mono(samples) => (samples[index], 0.0),
            Input::Stereo(samples) => (samples[2 * index], samples[2 * index + 1]),
        }
    }

    pub(crate) fn mono(&self, index: usize) -> f32 {
        match self {
            Input::Mono(samples) => samples[index],
            Input::Stereo(samples) => 0.5 * (samples[2 * index] + samples[2 * index + 1]),
        }
    }

    pub(crate) fn check_output(&self, output: &[f32]) -> usize {
        let frames = self.frames();
        assert_eq!(
            output.len(),
            2 * frames,
            "the output must hold one stereo frame per input frame"
        );
        frames
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum Panning {
    #[default]
    Hrtf,
    EqualPower,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct StereoPlacement {
    pub pan: f32,
    pub distance: f32,
    pub attenuation: Attenuation,
    pub gain: f32,
}

impl Default for StereoPlacement {
    fn default() -> StereoPlacement {
        StereoPlacement {
            pan: 0.0,
            distance: 0.0,
            attenuation: Attenuation::DEFAULT,
            gain: 1.0,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SpatialPlacement {
    pub position: Vec3,
    pub attenuation: Attenuation,
    pub gain: f32,
    pub panning: Panning,
}

impl Default for SpatialPlacement {
    fn default() -> SpatialPlacement {
        SpatialPlacement {
            position: Vec3::NEG_Z,
            attenuation: Attenuation::DEFAULT,
            gain: 1.0,
            panning: Panning::Hrtf,
        }
    }
}
