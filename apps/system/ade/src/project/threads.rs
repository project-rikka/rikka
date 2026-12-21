use std::collections::HashMap;

use ade_thread::{Store, Summary, Thread};
use rikka_app::prelude::*;

#[derive(Debug, Default, State)]
pub(crate) struct Threads {
    listed: Tracked<Vec<Summary>>,
    loaded: Tracked<HashMap<String, Thread>>,
}

impl Threads {
    #[must_use]
    pub(crate) fn listed(&self) -> &[Summary] {
        &self.listed
    }

    #[must_use]
    pub(crate) fn first(&self) -> String {
        self.listed
            .first()
            .map(Summary::id)
            .unwrap_or_default()
            .to_owned()
    }

    #[must_use]
    pub(crate) fn summary(&self, id: &str) -> Option<&Summary> {
        self.listed.iter().find(|summary| summary.id() == id)
    }

    #[must_use]
    pub(crate) fn get(&self, id: &str) -> Option<&Thread> {
        self.loaded.get(id)
    }

    #[must_use]
    pub(crate) fn get_mut(&mut self, id: &str) -> Option<&mut Thread> {
        self.loaded.get_mut(id)
    }

    #[must_use]
    pub(crate) fn holds(&self, id: &str) -> bool {
        self.loaded.contains_key(id)
    }

    #[must_use]
    pub(crate) fn is_listed(&self, id: &str) -> bool {
        self.listed.iter().any(|summary| summary.id() == id)
    }

    pub(crate) fn loaded(&self) -> impl Iterator<Item = &Thread> {
        self.loaded.values()
    }

    pub(crate) fn recall(&mut self, listed: Vec<Summary>) {
        let known: Vec<Summary> = listed
            .into_iter()
            .filter(|summary| !self.is_listed(summary.id()))
            .collect();
        self.listed.splice(..0, known);
        self.listed
            .sort_by_key(|summary| std::cmp::Reverse(summary.updated()));
    }

    pub(crate) fn begin(&mut self, thread: Thread) {
        self.listed.insert(0, thread.summary());
        self.loaded.insert(thread.id().to_owned(), thread);
    }

    pub(crate) fn opened(&mut self, thread: Thread) {
        if !self.is_listed(thread.id()) {
            return;
        }
        self.loaded.entry(thread.id().to_owned()).or_insert(thread);
    }

    pub(crate) fn take(&mut self, id: &str) -> Option<Thread> {
        self.loaded.remove(id)
    }

    pub(crate) fn forget(&mut self, id: &str) {
        self.listed.retain(|summary| summary.id() != id);
        self.loaded.remove(id);
    }

    pub(crate) fn keep(&mut self, id: &str, store: Option<&Store>) {
        let Some(thread) = self.loaded.get(id) else {
            return;
        };
        if let Some(store) = store {
            store.keep(thread);
        }
        let summary = thread.summary();
        self.list(summary);
    }

    pub(crate) fn list(&mut self, summary: Summary) {
        let at = self
            .listed
            .iter()
            .position(|listed| listed.id() == summary.id());
        if at.is_some_and(|at| self.listed[at] == summary) {
            return;
        }
        if let Some(at) = at {
            self.listed.remove(at);
        }
        let to = self
            .listed
            .iter()
            .position(|listed| listed.updated() <= summary.updated())
            .unwrap_or(self.listed.len());
        self.listed.insert(to, summary);
    }

    pub(crate) fn release_unless(&mut self, keep: impl Fn(&str) -> bool) -> Vec<Thread> {
        let Self { listed, loaded } = self;
        let released = |id: &str| !keep(id) && listed.iter().any(|summary| summary.id() == id);
        if !loaded.keys().any(|id| released(id)) {
            return Vec::new();
        }
        loaded
            .extract_if(|id, _| released(id))
            .map(|(_, thread)| thread)
            .collect()
    }
}
