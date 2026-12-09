use animator_prop::Anchor;
use animator_track::{Keyframe, Tracks};
use rikka_keyframe::Framed;

const FRAME_SLACK: f32 = 1e-3;

pub(crate) fn whole_frame(frame: f32) -> u32 {
    (frame + FRAME_SLACK).max(0.0).floor() as u32
}

#[derive(Clone, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum ParentSubject {
    Root,
    Bone(String),
}

impl ParentSubject {
    const ROOT_NAME: &'static str = "root";

    #[must_use]
    pub fn bone(&self) -> Option<&str> {
        match self {
            Self::Root => None,
            Self::Bone(name) => Some(name),
        }
    }

    #[must_use]
    pub fn name(&self) -> &str {
        self.bone().unwrap_or(Self::ROOT_NAME)
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Hash)]
pub enum OutsideParent {
    #[default]
    Unset,
    Ground,
    Bone(Anchor),
}

impl OutsideParent {
    #[must_use]
    pub fn is_set(&self) -> bool {
        !matches!(self, Self::Unset)
    }

    #[must_use]
    pub fn anchor(&self) -> Option<&Anchor> {
        match self {
            Self::Bone(anchor) => Some(anchor),
            Self::Unset | Self::Ground => None,
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct OutsideParentKey {
    pub subject: ParentSubject,
    pub frame: u32,
    pub parent: OutsideParent,
}

impl Framed for OutsideParentKey {
    type Frame = u32;

    fn frame(&self) -> u32 {
        self.frame
    }
}

impl Keyframe for OutsideParentKey {
    type Id = ParentSubject;

    fn id(&self) -> &ParentSubject {
        &self.subject
    }

    fn at_frame(self, frame: u32) -> Self {
        Self { frame, ..self }
    }
}

pub(crate) fn held_at<'a>(
    tracks: &'a Tracks<OutsideParentKey>,
    subject: &ParentSubject,
    frame: f32,
) -> &'a OutsideParent {
    const UNSET: &OutsideParent = &OutsideParent::Unset;
    tracks
        .at_or_before(subject, whole_frame(frame))
        .map_or(UNSET, |key| &key.parent)
}

#[derive(Clone, Debug, PartialEq)]
pub struct FollowKey {
    pub frame: u32,
    pub anchor: Option<Anchor>,
}

impl FollowKey {
    pub const TRACK: &'static str = "follow";
}

impl Framed for FollowKey {
    type Frame = u32;

    fn frame(&self) -> u32 {
        self.frame
    }
}

impl Keyframe for FollowKey {
    type Id = ();

    fn id(&self) -> &() {
        &()
    }

    fn at_frame(self, frame: u32) -> Self {
        Self { frame, ..self }
    }
}
