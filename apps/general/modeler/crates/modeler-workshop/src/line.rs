use std::sync::{Arc, OnceLock};

use modeler_project::VersionId;
use rikka_rk3d::Document;

use crate::Told;

/// What a change came to on its own base, once it is carried out. Refused ones come to nothing.
pub(crate) type Outcome = Arc<OnceLock<Arc<Document>>>;

#[derive(Clone, Debug)]
pub(crate) enum Start {
    Version(Arc<Document>),
    After(Outcome),
}

/// What a change is made to: a version that was shown, or what an earlier change comes to.
#[derive(Clone, Debug)]
pub struct Base {
    pub(crate) start: Start,
    pub(crate) outcome: Outcome,
}

impl From<Arc<Document>> for Base {
    fn from(document: Arc<Document>) -> Base {
        Base {
            start: Start::Version(document),
            outcome: Outcome::default(),
        }
    }
}

/// The version a change made.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Made {
    pub version: VersionId,
    /// Someone else changed something since the base, which the version holds too.
    pub is_joined: bool,
}

/// Changes to one thing that are handed in one after another without waiting for the answers.
/// Each is made to what the one before it comes to.
#[derive(Clone, Debug)]
pub struct Line {
    name: Arc<()>,
    base: Arc<Document>,
    last: Option<Outcome>,
    waiting: u32,
    is_apart: bool,
}

/// Tells the answer to one change of a [`Line`].
#[derive(Clone, Debug)]
pub struct Ticket {
    line: Arc<()>,
    /// The version the change was made to, unless it was made to what another change came to.
    pub before: Option<Arc<Document>>,
}

/// How a [`Line`] stands to the shown version.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Standing {
    /// More answers are to come, or this one was for another line.
    Waiting,
    /// The version holds what was handed in and nothing else.
    Level,
    /// The version holds changes of others, or lacks one that was refused.
    Apart,
}

impl Line {
    #[must_use]
    pub fn new(base: Arc<Document>) -> Line {
        Line {
            name: Arc::new(()),
            base,
            last: None,
            waiting: 0,
            is_apart: false,
        }
    }

    /// The version the line goes on from.
    #[must_use]
    pub fn base(&self) -> &Arc<Document> {
        &self.base
    }

    #[must_use]
    pub fn is_waiting(&self) -> bool {
        self.waiting > 0
    }

    /// Whether nothing was handed in since the line followed this version.
    #[must_use]
    pub fn is_at(&self, document: &Arc<Document>) -> bool {
        self.last.is_none() && Arc::ptr_eq(&self.base, document)
    }

    /// What the line has come to without the changes of others, or nothing after a refusal and
    /// before the last answer.
    #[must_use]
    pub fn held(&self) -> Option<&Arc<Document>> {
        match &self.last {
            Some(last) => last.get(),
            None => Some(&self.base),
        }
    }

    /// The base for the next change.
    pub fn hand_in(&mut self) -> (Base, Ticket) {
        let outcome = Outcome::default();
        self.waiting += 1;
        let (start, before) = match self.last.replace(Arc::clone(&outcome)) {
            Some(last) => (Start::After(last), None),
            None => {
                let base = Arc::clone(&self.base);
                (Start::Version(Arc::clone(&base)), Some(base))
            }
        };
        let ticket = Ticket {
            line: Arc::clone(&self.name),
            before,
        };
        (Base { start, outcome }, ticket)
    }

    /// Takes the answer to a change in. The line stays on what was handed in until it follows a
    /// version.
    pub fn settle(&mut self, ticket: &Ticket, made: &Told<Made>) -> Standing {
        if !Arc::ptr_eq(&self.name, &ticket.line) {
            return Standing::Waiting;
        }
        self.waiting = self.waiting.saturating_sub(1);
        self.is_apart |= made.as_ref().map_or(true, |made| made.is_joined);
        match (self.waiting, self.is_apart) {
            (0, false) => Standing::Level,
            (0, true) => Standing::Apart,
            _ => Standing::Waiting,
        }
    }

    /// Goes on from another version.
    pub fn follow(&mut self, document: Arc<Document>) {
        (self.base, self.last, self.is_apart) = (document, None, false);
    }
}
