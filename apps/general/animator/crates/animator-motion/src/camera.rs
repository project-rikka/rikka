use animator_prop::Anchor;
use animator_track::Tracks;
use rikka_mmd::{FRAMES_PER_SECOND, VmdCameraFrame, VmdCameraPose};

use crate::cut::{Cut, CutKey};
use crate::incoming::Merge;
use crate::outside::{FollowKey, whole_frame};

#[derive(Clone, Debug, Default, PartialEq)]
pub struct CameraMotion {
    tracks: Tracks<VmdCameraFrame>,
    follows: Tracks<FollowKey>,
    cuts: Tracks<CutKey>,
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
    pub fn cuts(&self) -> &Tracks<CutKey> {
        &self.cuts
    }

    pub fn cuts_mut(&mut self) -> &mut Tracks<CutKey> {
        &mut self.cuts
    }

    #[must_use]
    pub fn keys(&self) -> &[VmdCameraFrame] {
        self.tracks.keys(&())
    }

    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.tracks.is_empty() && self.follows.is_empty() && self.cuts.is_empty()
    }

    #[must_use]
    pub fn last_frame(&self) -> u32 {
        self.tracks
            .last_frame()
            .into_iter()
            .chain(self.follows.last_frame())
            .chain(self.cuts.last_frame())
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

    pub fn rename_item(&mut self, from: &str, to: &str) -> bool {
        let renamed: Vec<CutKey> = self
            .cuts
            .all_keys()
            .filter(|key| key.cut.item() == Some(from))
            .map(|key| CutKey {
                frame: key.frame,
                cut: Cut::Item(to.to_owned()),
            })
            .collect();
        let changed = !renamed.is_empty();
        for key in renamed {
            self.cuts.insert(key);
        }
        changed
    }

    #[must_use]
    pub fn cut_at(&self, seconds: f32) -> &Cut {
        self.cuts
            .at_or_before(&(), whole_frame(seconds * FRAMES_PER_SECOND))
            .map_or(Cut::SCENE, |key| &key.cut)
    }
}

impl FromIterator<VmdCameraFrame> for CameraMotion {
    fn from_iter<I: IntoIterator<Item = VmdCameraFrame>>(frames: I) -> Self {
        Self {
            tracks: frames.into_iter().collect(),
            follows: Tracks::default(),
            cuts: Tracks::default(),
        }
    }
}

impl Merge for CameraMotion {
    fn merge_into(&mut self, other: Self) {
        self.tracks.merge(other.tracks);
        self.follows.merge(other.follows);
        self.cuts.merge(other.cuts);
    }
}
