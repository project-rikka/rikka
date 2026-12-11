use animator_fluid::EmitterKey;
use animator_look::LookKey;
use animator_motion::{CutKey, FollowKey, MorphKey, OutsideParentKey, PartKey};
use animator_prop::{AnchorKey, PropKey};
use animator_sheet::Lane;
use animator_sound::SoundKey;
use animator_track::Keyframe;
use animator_wardrobe::ShownKey;
use animator_wind::WindKey;
use rikka_keyframe::Framed;
use rikka_mmd::{VmdBoneFrame, VmdCameraFrame, VmdPropertyFrame};
use rustc_hash::FxHashSet;

#[derive(Clone, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct KeyId {
    pub lane: Lane,
    pub frame: u32,
}

impl KeyId {
    #[must_use]
    pub fn new(lane: Lane, frame: u32) -> Self {
        Self { lane, frame }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum KeyKind {
    Bone,
    Morph,
    Camera,
    Part,
    Look,
    Fluid,
    Wind,
    Prop,
    Anchor,
    Sound,
    OutsideParent,
    Follow,
    Cut,
    Switch,
    Outfit,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Key {
    Bone(VmdBoneFrame),
    Morph(MorphKey),
    Camera(VmdCameraFrame),
    Part(PartKey),
    Look(LookKey),
    Fluid(EmitterKey),
    Wind(WindKey),
    Prop(PropKey),
    Anchor(AnchorKey),
    Sound(SoundKey),
    OutsideParent(OutsideParentKey),
    Follow(FollowKey),
    Cut(CutKey),
    Switch(VmdPropertyFrame),
    Outfit(ShownKey),
}

macro_rules! each_key {
    ($key:expr, $bound:ident => $body:expr) => {
        match $key {
            $crate::keys::Key::Bone($bound) => $body,
            $crate::keys::Key::Morph($bound) => $body,
            $crate::keys::Key::Camera($bound) => $body,
            $crate::keys::Key::Part($bound) => $body,
            $crate::keys::Key::Look($bound) => $body,
            $crate::keys::Key::Fluid($bound) => $body,
            $crate::keys::Key::Wind($bound) => $body,
            $crate::keys::Key::Prop($bound) => $body,
            $crate::keys::Key::Anchor($bound) => $body,
            $crate::keys::Key::Sound($bound) => $body,
            $crate::keys::Key::OutsideParent($bound) => $body,
            $crate::keys::Key::Follow($bound) => $body,
            $crate::keys::Key::Cut($bound) => $body,
            $crate::keys::Key::Switch($bound) => $body,
            $crate::keys::Key::Outfit($bound) => $body,
        }
    };
}

macro_rules! map_key {
    ($key:expr, $bound:ident => $body:expr) => {
        match $key {
            $crate::keys::Key::Bone($bound) => $crate::keys::Key::Bone($body),
            $crate::keys::Key::Morph($bound) => $crate::keys::Key::Morph($body),
            $crate::keys::Key::Camera($bound) => $crate::keys::Key::Camera($body),
            $crate::keys::Key::Part($bound) => $crate::keys::Key::Part($body),
            $crate::keys::Key::Look($bound) => $crate::keys::Key::Look($body),
            $crate::keys::Key::Fluid($bound) => $crate::keys::Key::Fluid($body),
            $crate::keys::Key::Wind($bound) => $crate::keys::Key::Wind($body),
            $crate::keys::Key::Prop($bound) => $crate::keys::Key::Prop($body),
            $crate::keys::Key::Anchor($bound) => $crate::keys::Key::Anchor($body),
            $crate::keys::Key::Sound($bound) => $crate::keys::Key::Sound($body),
            $crate::keys::Key::OutsideParent($bound) => $crate::keys::Key::OutsideParent($body),
            $crate::keys::Key::Follow($bound) => $crate::keys::Key::Follow($body),
            $crate::keys::Key::Cut($bound) => $crate::keys::Key::Cut($body),
            $crate::keys::Key::Switch($bound) => $crate::keys::Key::Switch($body),
            $crate::keys::Key::Outfit($bound) => $crate::keys::Key::Outfit($body),
        }
    };
}

pub(crate) use {each_key, map_key};

pub(crate) trait Laned: Keyframe + 'static {
    fn id_in(lane: &Lane) -> Option<&Self::Id>;

    fn lane(id: &Self::Id) -> Lane;

    fn into_key(self) -> Key;

    fn from_key(key: &Key) -> Option<&Self>;
}

macro_rules! laned {
    ($($key:ty => $variant:ident;)+) => {
        $(impl Laned for $key {
            fn id_in(lane: &Lane) -> Option<&Self::Id> {
                match lane {
                    Lane::$variant(id) => Some(id),
                    _ => None,
                }
            }

            fn lane(id: &Self::Id) -> Lane {
                Lane::$variant(id.clone())
            }

            fn into_key(self) -> Key {
                Key::$variant(self)
            }

            fn from_key(key: &Key) -> Option<&Self> {
                match key {
                    Key::$variant(key) => Some(key),
                    _ => None,
                }
            }
        })+
    };
}

laned! {
    VmdBoneFrame => Bone;
    MorphKey => Morph;
    PartKey => Part;
    LookKey => Look;
    EmitterKey => Fluid;
    WindKey => Wind;
    PropKey => Prop;
    SoundKey => Sound;
    OutsideParentKey => OutsideParent;
    ShownKey => Outfit;
}

impl Laned for VmdCameraFrame {
    fn id_in(lane: &Lane) -> Option<&()> {
        matches!(lane, Lane::Camera).then_some(&())
    }

    fn lane((): &()) -> Lane {
        Lane::Camera
    }

    fn into_key(self) -> Key {
        Key::Camera(self)
    }

    fn from_key(key: &Key) -> Option<&Self> {
        match key {
            Key::Camera(key) => Some(key),
            _ => None,
        }
    }
}

impl Laned for AnchorKey {
    fn id_in(lane: &Lane) -> Option<&()> {
        matches!(lane, Lane::Anchor).then_some(&())
    }

    fn lane((): &()) -> Lane {
        Lane::Anchor
    }

    fn into_key(self) -> Key {
        Key::Anchor(self)
    }

    fn from_key(key: &Key) -> Option<&Self> {
        match key {
            Key::Anchor(key) => Some(key),
            _ => None,
        }
    }
}

impl Laned for VmdPropertyFrame {
    fn id_in(lane: &Lane) -> Option<&()> {
        matches!(lane, Lane::Switches).then_some(&())
    }

    fn lane((): &()) -> Lane {
        Lane::Switches
    }

    fn into_key(self) -> Key {
        Key::Switch(self)
    }

    fn from_key(key: &Key) -> Option<&Self> {
        match key {
            Key::Switch(key) => Some(key),
            _ => None,
        }
    }
}

impl Laned for FollowKey {
    fn id_in(lane: &Lane) -> Option<&()> {
        matches!(lane, Lane::Follow).then_some(&())
    }

    fn lane((): &()) -> Lane {
        Lane::Follow
    }

    fn into_key(self) -> Key {
        Key::Follow(self)
    }

    fn from_key(key: &Key) -> Option<&Self> {
        match key {
            Key::Follow(key) => Some(key),
            _ => None,
        }
    }
}

impl Laned for CutKey {
    fn id_in(lane: &Lane) -> Option<&()> {
        matches!(lane, Lane::Cut).then_some(&())
    }

    fn lane((): &()) -> Lane {
        Lane::Cut
    }

    fn into_key(self) -> Key {
        Key::Cut(self)
    }

    fn from_key(key: &Key) -> Option<&Self> {
        match key {
            Key::Cut(key) => Some(key),
            _ => None,
        }
    }
}

fn lane_of<K: Laned>(key: &K) -> Lane {
    K::lane(key.id())
}

impl Key {
    #[must_use]
    pub fn id(&self) -> KeyId {
        KeyId::new(each_key!(self, key => lane_of(key)), self.frame())
    }

    #[must_use]
    pub fn frame(&self) -> u32 {
        each_key!(self, key => key.frame())
    }

    #[must_use]
    pub fn with_frame(self, frame: u32) -> Self {
        map_key!(self, key => key.at_frame(frame))
    }

    #[must_use]
    pub fn kind(&self) -> KeyKind {
        match self {
            Self::Bone(_) => KeyKind::Bone,
            Self::Morph(_) => KeyKind::Morph,
            Self::Camera(_) => KeyKind::Camera,
            Self::Part(_) => KeyKind::Part,
            Self::Look(_) => KeyKind::Look,
            Self::Fluid(_) => KeyKind::Fluid,
            Self::Wind(_) => KeyKind::Wind,
            Self::Prop(_) => KeyKind::Prop,
            Self::Anchor(_) => KeyKind::Anchor,
            Self::Sound(_) => KeyKind::Sound,
            Self::OutsideParent(_) => KeyKind::OutsideParent,
            Self::Follow(_) => KeyKind::Follow,
            Self::Cut(_) => KeyKind::Cut,
            Self::Switch(_) => KeyKind::Switch,
            Self::Outfit(_) => KeyKind::Outfit,
        }
    }
}

pub(crate) fn ids(keys: &[Key]) -> FxHashSet<KeyId> {
    keys.iter().map(Key::id).collect()
}
