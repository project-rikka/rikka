use rikka_languages::Language;

use crate::passage::Passage;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Translated<M> {
    passage: Passage<M>,
    source: Option<Language>,
}

impl<M> Translated<M> {
    pub(crate) fn new(passage: Passage<M>, source: Option<Language>) -> Translated<M> {
        Translated { passage, source }
    }

    #[must_use]
    pub fn passage(&self) -> &Passage<M> {
        &self.passage
    }

    #[must_use]
    pub fn source(&self) -> Option<Language> {
        self.source
    }
}
