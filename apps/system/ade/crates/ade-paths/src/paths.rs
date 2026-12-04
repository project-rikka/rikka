use std::path::Path;

use rikka_fuzzy::{Haystack, Needle, best};

use crate::path_match::PathMatch;
use crate::walk;

#[derive(Debug, Default)]
pub struct Paths {
    entries: Vec<Entry>,
}

#[derive(Debug)]
struct Entry {
    path: String,
    haystack: Haystack,
}

impl Entry {
    fn new(path: String) -> Entry {
        let haystack = Haystack::new(&path);
        Entry { path, haystack }
    }
}

impl Paths {
    #[must_use]
    pub fn walk(root: &Path) -> Paths {
        let (paths, truncated) = walk::walk(root);
        if truncated {
            tracing::info!(path = %root.display(), limit = walk::MOST, "path listing truncated");
        }
        Paths::listed(paths)
    }

    #[must_use]
    pub fn listed(paths: Vec<String>) -> Paths {
        Paths {
            entries: paths.into_iter().map(Entry::new).collect(),
        }
    }

    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    #[must_use]
    pub fn matching(&self, query: &str, most: usize) -> Vec<PathMatch> {
        let needle = Needle::with_smart_case(query);
        self.ranked(&needle, most, |_| true)
            .into_iter()
            .map(|entry| PathMatch::new(&entry.path))
            .collect()
    }

    #[must_use]
    pub fn files(&self, query: &str, most: usize) -> Vec<PathMatch> {
        let needle = Needle::with_smart_case(query);
        let mut positions = Vec::new();
        self.ranked(&needle, most, |path| !path.ends_with('/'))
            .into_iter()
            .map(|entry| {
                let _ = needle.positions(&entry.haystack, &mut positions);
                PathMatch::picked(&entry.path, &positions)
            })
            .collect()
    }

    fn ranked(&self, needle: &Needle, most: usize, keep: impl Fn(&str) -> bool) -> Vec<&Entry> {
        let candidates = self.entries.iter().filter(|entry| keep(&entry.path));
        if needle.is_empty() {
            return candidates.take(most).collect();
        }
        let scored = candidates.filter_map(|entry| Some((needle.find(&entry.haystack)?, entry)));
        best(scored, most)
            .into_iter()
            .map(|(_, entry)| entry)
            .collect()
    }
}
