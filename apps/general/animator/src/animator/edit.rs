use std::sync::Arc;

use animator_cast::Resolution;
use animator_cloth::FigurePhysics;
use animator_document::ReferenceVideo;
use animator_edit::{Change, Undoable};
use animator_motion::Mode;
use animator_sound::Arrangement;
use rikka_physics_tailor::ClothSettings;

use crate::animator::subject_motion::SubjectMotion;

#[derive(Clone, Debug)]
pub(crate) struct Pair<T> {
    before: T,
    after: T,
}

impl<T> Pair<T> {
    pub(crate) fn new(before: T, after: T) -> Self {
        Self { before, after }
    }

    pub(crate) fn toward(&self, forward: bool) -> &T {
        match forward {
            true => &self.after,
            false => &self.before,
        }
    }
}

impl<T: PartialEq> Pair<T> {
    pub(crate) fn is_empty(&self) -> bool {
        self.before == self.after
    }
}

#[derive(Clone, Debug)]
pub(crate) enum Edit {
    Keys(Change),
    Mode(Pair<Mode>),
    Replaced(Pair<Option<SubjectMotion>>),
    Cloth(Pair<Arc<ClothSettings>>),
    Physics(Pair<FigurePhysics>),
    Sound(Pair<Arc<Arrangement>>),
    Reference(Pair<Option<ReferenceVideo>>),
    Output(Pair<Resolution>),
}

impl Edit {
    pub(crate) fn merge(held: &mut Self, next: Self) {
        match (held, next) {
            (Self::Replaced(held), Self::Replaced(next)) => held.after = next.after,
            (Self::Sound(held), Self::Sound(next)) => held.after = next.after,
            (Self::Reference(held), Self::Reference(next)) => held.after = next.after,
            _ => {}
        }
    }
}

impl Undoable for Edit {
    fn is_empty(&self) -> bool {
        match self {
            Self::Keys(change) => change.is_empty(),
            Self::Mode(pair) => pair.is_empty(),
            Self::Replaced(pair) => pair.is_empty(),
            Self::Cloth(pair) => pair.is_empty(),
            Self::Physics(pair) => pair.is_empty(),
            Self::Sound(pair) => pair.is_empty(),
            Self::Reference(pair) => pair.is_empty(),
            Self::Output(pair) => pair.is_empty(),
        }
    }
}
