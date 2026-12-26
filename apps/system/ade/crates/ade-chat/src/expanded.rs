use std::collections::HashSet;
use std::hash::{Hash, Hasher};

use ade_outline::Detail;

#[derive(Clone, Debug, Default)]
pub(crate) struct Expanded {
    detail: Detail,
    toggled: HashSet<String>,
    runs: HashSet<String>,
    summaries: HashSet<u64>,
}

impl Expanded {
    pub(crate) fn new(detail: Detail) -> Expanded {
        Expanded {
            detail,
            ..Expanded::default()
        }
    }

    pub(crate) fn detail(&self) -> Detail {
        self.detail
    }

    pub(crate) fn holds(&self, call: &str) -> bool {
        let opens = self.detail == Detail::Every;
        opens != self.toggled.contains(call)
    }

    pub(crate) fn toggle(&mut self, call: String) {
        if !self.toggled.remove(&call) {
            self.toggled.insert(call);
        }
    }

    pub(crate) fn holds_run<'a>(&self, calls: impl IntoIterator<Item = &'a str>) -> bool {
        calls.into_iter().any(|call| self.runs.contains(call))
    }

    pub(crate) fn toggle_run(&mut self, calls: &[String]) {
        if self.holds_run(calls.iter().map(String::as_str)) {
            for call in calls {
                self.runs.remove(call);
            }
        } else if let Some(first) = calls.first() {
            self.runs.insert(first.clone());
        }
    }

    pub(crate) fn toggle_only(&mut self, call: String) {
        match self.holds(&call) {
            true => self.runs.remove(&call),
            false => self.runs.insert(call.clone()),
        };
        self.toggle(call);
    }

    pub(crate) fn hash_toggles(&self, call: &str, hasher: &mut impl Hasher) {
        if self.toggled.contains(call) {
            ("call", call).hash(hasher);
        }
        if self.runs.contains(call) {
            ("run", call).hash(hasher);
        }
    }

    pub(crate) fn holds_summary(&self, turn: u64) -> bool {
        self.summaries.contains(&turn)
    }

    pub(crate) fn toggle_summary(&mut self, turn: u64) {
        if !self.summaries.remove(&turn) {
            self.summaries.insert(turn);
        }
    }

    pub(crate) fn is_untouched(&self) -> bool {
        self.toggled.is_empty() && self.runs.is_empty() && self.summaries.is_empty()
    }
}
