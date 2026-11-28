use std::collections::{HashMap, VecDeque};
use std::path::{Path, PathBuf};
use std::sync::Arc;

use rikka_sync::Mutex;

const MAX_PATHS: usize = 256;
const MAX_VERSIONS: usize = 4;
const MAX_BYTES: usize = 64 * 1024 * 1024;

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Version {
    content: Arc<str>,
    count: usize,
}

impl Version {
    pub(crate) fn lines(&self) -> Vec<&str> {
        match self.count {
            0 => Vec::new(),
            _ => self.content.split('\n').collect(),
        }
    }

    fn bytes(&self) -> usize {
        self.content.len()
    }
}

#[derive(Debug, Default)]
pub(crate) struct Shown {
    state: Mutex<State>,
}

#[derive(Debug, Default)]
struct State {
    versions: HashMap<PathBuf, VecDeque<Version>>,
    recent: VecDeque<PathBuf>,
    bytes: usize,
}

impl Shown {
    pub(crate) fn record(&self, path: &Path, lines: &[&str]) {
        let version = Version {
            content: lines.join("\n").into(),
            count: lines.len(),
        };
        self.state.lock().record(path, version);
    }

    pub(crate) fn versions(&self, path: &Path) -> Vec<Version> {
        self.state
            .lock()
            .versions
            .get(path)
            .map(|versions| versions.iter().cloned().collect())
            .unwrap_or_default()
    }
}

impl State {
    fn record(&mut self, path: &Path, version: Version) {
        let versions = self.versions.entry(path.to_owned()).or_default();
        if let Some(at) = versions.iter().position(|kept| *kept == version) {
            if let Some(kept) = versions.remove(at) {
                versions.push_front(kept);
            }
        } else {
            self.bytes += version.bytes();
            versions.push_front(version);
            while versions.len() > MAX_VERSIONS {
                if let Some(dropped) = versions.pop_back() {
                    self.bytes -= dropped.bytes();
                }
            }
        }

        self.recent.retain(|recent| recent != path);
        self.recent.push_front(path.to_owned());
        while self.recent.len() > 1 && (self.recent.len() > MAX_PATHS || self.bytes > MAX_BYTES) {
            if let Some(evicted) = self.recent.pop_back()
                && let Some(dropped) = self.versions.remove(&evicted)
            {
                self.bytes -= dropped.iter().map(Version::bytes).sum::<usize>();
            }
        }
    }
}
