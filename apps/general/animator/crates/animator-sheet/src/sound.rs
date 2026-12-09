use animator_sound::{SoundSetting, SoundTrack};

use crate::sheet::{Group, GroupKind, Lane, Sheet, Track};

impl Sheet {
    #[must_use]
    pub fn sound(track: &SoundTrack) -> Self {
        let automation = track.automation();
        let tracks = SoundSetting::ALL
            .iter()
            .filter(|setting| {
                setting.applies_to(track.placement())
                    || !automation.tracks().keys(*setting).is_empty()
            })
            .map(|setting| {
                Track::plain(
                    Lane::Sound(*setting),
                    automation
                        .tracks()
                        .keys(setting)
                        .iter()
                        .map(|key| key.frame)
                        .collect(),
                )
            })
            .collect();
        Self::new(vec![Group::new(GroupKind::Sound, tracks)])
    }
}
