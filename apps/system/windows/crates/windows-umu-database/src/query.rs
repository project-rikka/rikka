use crate::record::Record;

pub const DEFAULT_LIMIT: usize = 5;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Query {
    pub(crate) title: String,
    pub(crate) executable: Option<String>,
    pub(crate) limit: usize,
}

impl Query {
    #[must_use]
    pub fn new(title: impl Into<String>) -> Query {
        Query {
            title: title.into(),
            executable: None,
            limit: DEFAULT_LIMIT,
        }
    }

    #[must_use]
    pub fn with_executable(mut self, executable: impl Into<String>) -> Query {
        self.executable = Some(executable.into());
        self
    }

    #[must_use]
    pub fn with_limit(mut self, limit: usize) -> Query {
        self.limit = limit;
        self
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Score(pub(crate) u8);

impl Score {
    pub const CONFIDENT: Score = Score(80);

    #[must_use]
    pub fn value(self) -> u8 {
        self.0
    }

    #[must_use]
    pub fn is_confident(self) -> bool {
        self >= Score::CONFIDENT
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Reason {
    ExactTitle,
    Acronym,
    Executable,
    Words,
    Fuzzy,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Suggestion {
    pub record: Record,
    pub score: Score,
    pub reason: Reason,
}
