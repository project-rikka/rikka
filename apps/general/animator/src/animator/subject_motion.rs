use std::sync::Arc;

use animator_cast::Prop;
use animator_document::{Motion, PropRecord};
use animator_edit::{Key, KeyId, KeyKind, Keyed};
use animator_fluid::Emitter;
use animator_look::Look;
use animator_motion::{CameraMotion, Take};
use animator_prop::PropKind;
use animator_sound::SoundTrack;
use animator_wind::WindMotion;
use rustc_hash::FxHashSet;

#[derive(Clone, Debug, PartialEq)]
pub(crate) enum SubjectMotion {
    Take(Arc<Take>),
    Camera(Arc<CameraMotion>),
    Look(Arc<Look>),
    Emitter(Arc<Emitter>),
    Wind(Arc<WindMotion>),
    Prop(Arc<Prop>),
    Sound(Arc<SoundTrack>),
}

macro_rules! each_motion {
    ($motion:expr, $bound:ident => $body:expr) => {
        match $motion {
            SubjectMotion::Take($bound) => $body,
            SubjectMotion::Camera($bound) => $body,
            SubjectMotion::Look($bound) => $body,
            SubjectMotion::Emitter($bound) => $body,
            SubjectMotion::Wind($bound) => $body,
            SubjectMotion::Prop($bound) => $body,
            SubjectMotion::Sound($bound) => $body,
        }
    };
}

pub(crate) trait Subjective: Clone + PartialEq + Sized + 'static {
    fn wrap(motion: Arc<Self>) -> SubjectMotion;

    fn of(motion: &SubjectMotion) -> Option<&Arc<Self>>;
}

macro_rules! subjective {
    ($($motion:ty => $variant:ident;)+) => {
        $(impl Subjective for $motion {
            fn wrap(motion: Arc<Self>) -> SubjectMotion {
                SubjectMotion::$variant(motion)
            }

            fn of(motion: &SubjectMotion) -> Option<&Arc<Self>> {
                match motion {
                    SubjectMotion::$variant(motion) => Some(motion),
                    _ => None,
                }
            }
        })+
    };
}

subjective! {
    Take => Take;
    CameraMotion => Camera;
    Look => Look;
    Emitter => Emitter;
    WindMotion => Wind;
    Prop => Prop;
    SoundTrack => Sound;
}

impl SubjectMotion {
    pub(crate) fn is_empty(&self) -> bool {
        match self {
            Self::Take(take) => take.is_still(),
            Self::Camera(camera) => camera.is_empty(),
            Self::Look(_) => false,
            Self::Emitter(_) => false,
            Self::Wind(wind) => wind.is_empty(),
            Self::Prop(prop) => prop.motion.is_empty() && prop.take.is_still(),
            Self::Sound(track) => track.is_empty(),
        }
    }

    pub(crate) fn document(&self) -> Motion {
        match self {
            Self::Take(take) => Motion::Figure(Box::new((**take).clone())),
            Self::Camera(camera) => Motion::Camera(Box::new((**camera).clone())),
            Self::Look(look) => Motion::Look(Box::new((**look).clone())),
            Self::Emitter(emitter) => Motion::Fluid(Box::new((**emitter).clone())),
            Self::Wind(wind) => Motion::Wind(Box::new((**wind).clone())),
            Self::Prop(prop) => {
                let record = Box::new(PropRecord {
                    motion: prop.motion.clone(),
                    take: (*prop.take).clone(),
                });
                match prop.kind {
                    PropKind::Stage => Motion::Stage(record),
                    PropKind::Accessory | PropKind::Camera => Motion::Item(record),
                }
            }
            Self::Sound(track) => Motion::Sound(Box::new((**track).clone())),
        }
    }

    pub(crate) fn accepts(&self, kind: KeyKind, muscled: bool) -> bool {
        match (self, kind) {
            (Self::Take(_), KeyKind::Morph | KeyKind::OutsideParent | KeyKind::Outfit) => true,
            (Self::Take(_), KeyKind::Bone) => !muscled,
            (Self::Take(_), KeyKind::Part) => muscled,
            (Self::Camera(_), KeyKind::Camera | KeyKind::Follow | KeyKind::Cut) => true,
            (Self::Look(_), KeyKind::Look) => true,
            (Self::Emitter(_), KeyKind::Fluid) => true,
            (Self::Wind(_), KeyKind::Wind) => true,
            (Self::Prop(_), KeyKind::Prop | KeyKind::Bone | KeyKind::Morph | KeyKind::Outfit) => {
                true
            }
            (Self::Prop(prop), KeyKind::Anchor) => prop.kind.attaches(),
            (Self::Sound(_), KeyKind::Sound) => true,
            _ => false,
        }
    }
}

impl Keyed for SubjectMotion {
    fn every_key(&self) -> Vec<Key> {
        each_motion!(self, motion => motion.every_key())
    }

    fn gather_keys(&self, ids: &FxHashSet<KeyId>) -> Vec<Key> {
        each_motion!(self, motion => motion.gather_keys(ids))
    }

    fn remove_keys(&mut self, ids: &FxHashSet<KeyId>) {
        each_motion!(self, motion => motion.remove_keys(ids))
    }

    fn insert_keys(&mut self, keys: &[Key]) {
        each_motion!(self, motion => motion.insert_keys(keys))
    }
}
