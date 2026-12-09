use animator_track::Tracks;
use rikka_mmd::FRAMES_PER_SECOND;

use crate::key::SoundKey;
use crate::levels::SoundLevels;
use crate::setting::SoundSetting;

#[derive(Clone, Debug, Default, PartialEq)]
pub struct SoundAutomation {
    pub levels: SoundLevels,
    tracks: Tracks<SoundKey>,
}

impl SoundAutomation {
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.tracks.is_empty() && self.levels == SoundLevels::default()
    }

    #[must_use]
    pub fn tracks(&self) -> &Tracks<SoundKey> {
        &self.tracks
    }

    pub fn tracks_mut(&mut self) -> &mut Tracks<SoundKey> {
        &mut self.tracks
    }

    #[must_use]
    pub fn last_frame(&self) -> u32 {
        self.tracks.last_frame().unwrap_or(0)
    }

    #[must_use]
    pub fn value_at(&self, setting: SoundSetting, frame: f32) -> f32 {
        self.tracks
            .value_at(&setting, frame)
            .unwrap_or_else(|| self.levels.get(setting))
    }

    #[must_use]
    pub fn levels_at(&self, frame: f32) -> SoundLevels {
        let mut levels = self.levels;
        for setting in self.tracks.keyed() {
            levels.set(*setting, self.value_at(*setting, frame));
        }
        levels
    }

    #[must_use]
    pub fn levels_at_time(&self, time: f64) -> SoundLevels {
        self.levels_at((time * f64::from(FRAMES_PER_SECOND)) as f32)
    }

    #[must_use]
    pub fn changed_from(&self, before: &SoundAutomation) -> Option<u32> {
        if self.levels != before.levels {
            return Some(0);
        }
        self.tracks.changed_from(&before.tracks)
    }
}
