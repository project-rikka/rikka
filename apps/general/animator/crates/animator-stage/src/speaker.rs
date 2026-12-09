use std::sync::Arc;

use animator_cast::frame_of;
use animator_sound::{Attenuation, SoundLevels, SoundTrack, Source, TrackId};
use rikka_model::glam::{Mat4, Vec3};

use crate::Stage;
use crate::render::Render;
use crate::scene::Scene;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SpeakerFrame {
    pub track: TrackId,
    pub view_projection: Mat4,
    pub parent: Mat4,
    pub position: Vec3,
    pub attenuation: Attenuation,
    pub attached: bool,
}

impl SpeakerFrame {
    pub fn world(&self) -> Vec3 {
        self.parent.transform_point3(self.position)
    }
}

impl Stage {
    pub fn show_speakers(&mut self, tracks: Vec<Arc<SoundTrack>>) {
        let same = self.scene.speakers.len() == tracks.len()
            && self
                .scene
                .speakers
                .iter()
                .zip(&tracks)
                .all(|(one, two)| Arc::ptr_eq(one, two));
        if same {
            return;
        }
        self.change().speakers = tracks;
    }

    pub fn speaker_frames(&self) -> &[SpeakerFrame] {
        &self.outputs.speaker_frames
    }

    pub fn speaker_frame(&self, track: TrackId) -> Option<&SpeakerFrame> {
        self.outputs
            .speaker_frames
            .iter()
            .find(|frame| frame.track == track)
    }
}

impl Scene {
    pub(crate) fn sound_levels_at(&self, track: &SoundTrack, time: f32) -> SoundLevels {
        let mut levels = track.levels_at_time(f64::from(time));
        if let Some(held) = self.drafts.sound.at(track.id(), frame_of(time)) {
            held.apply(|setting, value| levels.set(setting, value));
        }
        levels
    }
}

impl Render {
    pub(crate) fn project_speakers(
        &self,
        scene: &Scene,
        view_projection: Mat4,
        time: f32,
    ) -> Vec<SpeakerFrame> {
        scene
            .speakers
            .iter()
            .filter_map(|track| {
                let source = track.placement().source()?;
                let parent = match source {
                    Source::Free => Mat4::IDENTITY,
                    held => self.anchor_world(held)?,
                };
                Some(SpeakerFrame {
                    track: track.id(),
                    view_projection,
                    parent,
                    position: scene.sound_levels_at(track, time).position(),
                    attenuation: *track.placement().attenuation(),
                    attached: *source != Source::Free,
                })
            })
            .collect()
    }
}
