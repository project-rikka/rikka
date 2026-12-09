use rikka_model_core::glam::Vec3;

use crate::gain::amplitude;
use crate::setting::SoundSetting;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SoundLevels {
    pub volume: f32,
    pub pan: f32,
    pub distance: f32,
    pub x: f32,
    pub y: f32,
    pub z: f32,
}

impl Default for SoundLevels {
    fn default() -> Self {
        Self {
            volume: 0.0,
            pan: 0.0,
            distance: 1.0,
            x: 0.0,
            y: 0.0,
            z: 0.0,
        }
    }
}

impl SoundLevels {
    #[must_use]
    pub fn get(&self, setting: SoundSetting) -> f32 {
        match setting {
            SoundSetting::Volume => self.volume,
            SoundSetting::Pan => self.pan,
            SoundSetting::Distance => self.distance,
            SoundSetting::X => self.x,
            SoundSetting::Y => self.y,
            SoundSetting::Z => self.z,
        }
    }

    pub fn set(&mut self, setting: SoundSetting, value: f32) {
        let slot = match setting {
            SoundSetting::Volume => &mut self.volume,
            SoundSetting::Pan => &mut self.pan,
            SoundSetting::Distance => &mut self.distance,
            SoundSetting::X => &mut self.x,
            SoundSetting::Y => &mut self.y,
            SoundSetting::Z => &mut self.z,
        };
        *slot = value;
    }

    #[must_use]
    pub fn gain(&self) -> f32 {
        amplitude(self.volume)
    }

    #[must_use]
    pub fn position(&self) -> Vec3 {
        Vec3::new(self.x, self.y, self.z)
    }
}
