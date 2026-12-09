use animator_track::{Keyframe, Sampled};
use rikka_keyframe::Framed;
use rikka_mmd::VmdCurve;

use crate::setting::SoundSetting;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SoundKey {
    pub setting: SoundSetting,
    pub frame: u32,
    pub value: f32,
    pub curve: VmdCurve,
}

impl Framed for SoundKey {
    type Frame = u32;

    fn frame(&self) -> u32 {
        self.frame
    }
}

impl Keyframe for SoundKey {
    type Id = SoundSetting;

    fn id(&self) -> &SoundSetting {
        &self.setting
    }

    fn at_frame(self, frame: u32) -> Self {
        Self { frame, ..self }
    }
}

impl Sampled for SoundKey {
    type Value = f32;

    fn value(&self) -> f32 {
        self.value
    }

    fn toward(&self, to: &Self, t: f32) -> f32 {
        self.setting.mix(self.value, to.value, to.curve.factor(t))
    }
}
