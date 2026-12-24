use std::collections::BTreeMap;
use std::path::PathBuf;

use rikka_file_format::JsonFormat;
use rikka_rk3d::{Digest, Key, PaintView};
use serde::{Deserialize, Serialize};

pub(crate) const FORMAT: JsonFormat = JsonFormat::new("rikka-modeler-journal");

/// The number of a version. Later versions have larger ones, and none is used twice.
pub type VersionId = u32;

/// Who made a version.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Author {
    Person,
    Agent,
}

/// What the disk remembers of a project: versions that each follow from one other. The
/// fingerprint of a version is the hash of the piece that lists its others.
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Journal {
    pub(crate) path: Option<PathBuf>,
    pub(crate) current: VersionId,
    pub(crate) next: VersionId,
    pub(crate) versions: BTreeMap<VersionId, Version>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Version {
    pub(crate) name: String,
    pub(crate) author: Author,
    /// In seconds since 1970.
    pub(crate) made_at: u64,
    pub(crate) parent: Option<VersionId>,
    /// The version redo leads to.
    pub(crate) followed_by: Option<VersionId>,
    pub(crate) fingerprint: Digest,
    pub(crate) references: BTreeMap<Key, Hung>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Hung {
    pub(crate) name: String,
    pub(crate) picture: Digest,
    pub(crate) size: [u32; 2],
    pub(crate) view: PaintView,
}

impl Journal {
    /// A version and everything it follows from, the latest first.
    pub(crate) fn line(&self, from: VersionId) -> impl Iterator<Item = VersionId> + '_ {
        std::iter::successors(Some(from), |id| self.versions.get(id)?.parent)
    }

    /// Adds a version after the current one and goes there.
    pub(crate) fn add(&mut self, version: Version) -> VersionId {
        let id = self.next;
        self.next += 1;
        self.versions.insert(id, version);
        self.go(id);
        id
    }

    /// Takes the current version out, so that another can take its place. Answers what it was
    /// made from; nothing changes when others follow it or it is the first.
    pub(crate) fn withdraw(&mut self) -> Option<VersionId> {
        let current = self.current;
        let parent = self.versions.get(&current)?.parent?;
        if self
            .versions
            .values()
            .any(|one| one.parent == Some(current))
        {
            return None;
        }
        self.versions.remove(&current);
        if let Some(parent) = self.versions.get_mut(&parent) {
            parent.followed_by = None;
        }
        self.current = parent;
        Some(parent)
    }

    /// Makes a version the current one, so that redo leads back along the way to it.
    pub(crate) fn go(&mut self, to: VersionId) {
        let line: Vec<VersionId> = self.line(to).collect();
        for pair in line.windows(2) {
            if let Some(parent) = self.versions.get_mut(&pair[1]) {
                parent.followed_by = Some(pair[0]);
            }
        }
        self.current = to;
    }

    /// Forgets versions until at most `most` are left: first the oldest ends of other lines,
    /// then the beginning of the current one.
    pub(crate) fn forget_beyond(&mut self, most: usize) {
        while self.versions.len() > most.max(1) {
            let line: Vec<VersionId> = self.line(self.current).collect();
            let is_end = |id: &VersionId| self.versions.values().all(|one| one.parent != Some(*id));
            let end = self
                .versions
                .keys()
                .copied()
                .find(|id| !line.contains(id) && is_end(id));
            let Some(forgotten) = end.or_else(|| line.last().copied()) else {
                return;
            };
            self.versions.remove(&forgotten);
            for version in self.versions.values_mut() {
                for link in [&mut version.parent, &mut version.followed_by] {
                    if *link == Some(forgotten) {
                        *link = None;
                    }
                }
            }
        }
    }
}
