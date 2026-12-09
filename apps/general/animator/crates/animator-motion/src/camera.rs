use animator_prop::Anchor;
use animator_track::Tracks;
use rikka_mmd::{FRAMES_PER_SECOND, VmdCameraFrame, VmdCameraPose};

use crate::incoming::Merge;
use crate::outside::{FollowKey, whole_frame};

#[derive(Clone, Debug, Default, PartialEq)]
pub struct CameraMotion {
    tracks: Tracks<VmdCameraFrame>,
    follows: Tracks<FollowKey>,
}

impl CameraMotion {
    #[must_use]
    pub fn tracks(&self) -> &Tracks<VmdCameraFrame> {
        &self.tracks
    }

    pub fn tracks_mut(&mut self) -> &mut Tracks<VmdCameraFrame> {
        &mut self.tracks
    }

    #[must_use]
    pub fn follows(&self) -> &Tracks<FollowKey> {
        &self.follows
    }

    pub fn follows_mut(&mut self) -> &mut Tracks<FollowKey> {
        &mut self.follows
    }

    #[must_use]
    pub fn keys(&self) -> &[VmdCameraFrame] {
        self.tracks.keys(&())
    }

    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.tracks.is_empty() && self.follows.is_empty()
    }

    #[must_use]
    pub fn last_frame(&self) -> u32 {
        self.tracks
            .last_frame()
            .into_iter()
            .chain(self.follows.last_frame())
            .max()
            .unwrap_or(0)
    }

    #[must_use]
    pub fn pose_at(&self, seconds: f32) -> Option<VmdCameraPose> {
        self.tracks.value_at(&(), seconds * FRAMES_PER_SECOND)
    }

    #[must_use]
    pub fn follow_at(&self, seconds: f32) -> Option<&Anchor> {
        self.follows
            .at_or_before(&(), whole_frame(seconds * FRAMES_PER_SECOND))?
            .anchor
            .as_ref()
    }

    #[must_use]
    pub fn follows_anyone(&self) -> bool {
        self.follows
            .all_keys()
            .any(|follow| follow.anchor.is_some())
    }
}

impl FromIterator<VmdCameraFrame> for CameraMotion {
    fn from_iter<I: IntoIterator<Item = VmdCameraFrame>>(frames: I) -> Self {
        Self {
            tracks: frames.into_iter().collect(),
            follows: Tracks::default(),
        }
    }
}

impl Merge for CameraMotion {
    fn merge_into(&mut self, other: Self) {
        self.tracks.merge(other.tracks);
        self.follows.merge(other.follows);
    }
}
