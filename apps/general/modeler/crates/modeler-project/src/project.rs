use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use rikka_rk3d::{Digest, Document, ElementRef, Key, Loaded, Overwrite, PartRef, Scope, compare};

use crate::error::{Error, Result};
use crate::journal::{Author, Hung, Journal, Version, VersionId};
use crate::reference::Reference;
use crate::store::Store;

const MOST_VERSIONS: usize = 500;
const HELD: usize = 12;

type References = Arc<BTreeMap<Key, Reference>>;

#[derive(Clone, Debug)]
struct Held {
    document: Arc<Document>,
    references: References,
}

/// One version in the history.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Entry {
    pub id: VersionId,
    /// The version it was made from. Versions with the same one are different ways to go on.
    pub parent: Option<VersionId>,
    pub name: String,
    pub author: Author,
    /// In seconds since 1970.
    pub made_at: u64,
    /// The file on disk holds this version.
    pub is_saved: bool,
}

/// A model being worked on, with its history.
#[derive(Debug)]
pub struct Project {
    store: Arc<Store>,
    journal: Journal,
    held: BTreeMap<VersionId, Held>,
    now: Held,
    saved: Option<Digest>,
}

fn folder_of(document: &Document, folder: &Path) -> PathBuf {
    folder.join(document.info.id.to_string())
}

impl Project {
    /// Starts with a document that no file holds yet. The history goes into a folder of the
    /// model below `folder`.
    pub fn begin(
        document: Document,
        name: impl Into<String>,
        author: Author,
        folder: &Path,
    ) -> Result<Project> {
        let store = Store::open(folder_of(&document, folder))?;
        let mut project = Project::empty(document, Arc::new(store));
        project.restart(name.into(), author, None)?;
        Ok(project)
    }

    /// Opens a file. When its history is known, it goes on from where the file stands, and what
    /// was done after the last save can be redone. Only one project at a time holds a model.
    pub fn open(
        path: &Path,
        name: impl Into<String>,
        author: Author,
        folder: &Path,
    ) -> Result<Project> {
        let loaded = Document::load(path)?;
        let store = Store::open(folder_of(&loaded.document, folder))?;
        Project::resume(loaded, path, name.into(), author, Arc::new(store))
    }

    /// Opens a file in place of this project, which may hold the same model.
    pub fn turn_to(&mut self, path: &Path, name: impl Into<String>, author: Author) -> Result<()> {
        let loaded = Document::load(path)?;
        let store = match loaded.document.info.id == self.now.document.info.id {
            true => Arc::clone(&self.store),
            false => Arc::new(Store::open(folder_of(
                &loaded.document,
                self.store.shelf(),
            ))?),
        };
        *self = Project::resume(loaded, path, name.into(), author, store)?;
        Ok(())
    }

    fn resume(
        loaded: Loaded,
        path: &Path,
        name: String,
        author: Author,
        store: Arc<Store>,
    ) -> Result<Project> {
        let Loaded {
            document,
            fingerprint,
        } = loaded;
        let mut project = Project::empty(document, store);
        project.saved = Some(fingerprint);
        match project.known(fingerprint) {
            Ok(Some((journal, at, references))) => {
                project.now.references = references;
                project.journal = journal;
                project.journal.path = Some(path.to_path_buf());
                project.journal.go(at);
                project.hold(at, project.now.clone());
                project.store.write(&project.journal)?;
                project.sweep();
                return Ok(project);
            }
            Ok(None) => {}
            Err(error) => tracing::warn!(%error, "starting a new history"),
        }
        project.restart(name, author, Some(path.to_path_buf()))?;
        Ok(project)
    }

    /// The history on disk, if it has a version with this fingerprint.
    fn known(&self, fingerprint: Digest) -> Result<Option<(Journal, VersionId, References)>> {
        let Some(journal) = self.store.journal()? else {
            return Ok(None);
        };
        let holds = |id: &VersionId| {
            let version = journal.versions.get(id);
            version.is_some_and(|version| version.fingerprint == fingerprint)
        };
        let last = journal.versions.keys().rev().copied().find(holds);
        let Some(at) = Some(journal.current).filter(holds).or(last) else {
            return Ok(None);
        };
        let references = self.references_of(&journal.versions[&at])?;
        Ok(Some((journal, at, references)))
    }

    /// Begins a history that knows only what is shown now.
    fn restart(&mut self, name: String, author: Author, path: Option<PathBuf>) -> Result<()> {
        self.journal = Journal {
            path,
            ..Journal::default()
        };
        self.push(name, author, None, self.now.clone())?;
        self.sweep();
        Ok(())
    }

    fn empty(document: Document, store: Arc<Store>) -> Project {
        Project {
            store,
            journal: Journal::default(),
            held: BTreeMap::new(),
            now: Held {
                document: Arc::new(document),
                references: References::default(),
            },
            saved: None,
        }
    }

    #[must_use]
    pub fn document(&self) -> &Arc<Document> {
        &self.now.document
    }

    #[must_use]
    pub fn references(&self) -> &References {
        &self.now.references
    }

    #[must_use]
    pub fn path(&self) -> Option<&Path> {
        self.journal.path.as_deref()
    }

    /// Whether the file holds something else than what is shown.
    #[must_use]
    pub fn is_modified(&self) -> bool {
        let current = self.journal.versions.get(&self.journal.current);
        current.map(|version| version.fingerprint) != self.saved
    }

    /// Every version, the oldest first.
    #[must_use]
    pub fn history(&self) -> Vec<Entry> {
        let versions = self.journal.versions.iter();
        versions
            .map(|(&id, version)| Entry {
                id,
                parent: version.parent,
                name: version.name.clone(),
                author: version.author,
                made_at: version.made_at,
                is_saved: Some(version.fingerprint) == self.saved,
            })
            .collect()
    }

    /// The version that is shown.
    #[must_use]
    pub fn current(&self) -> VersionId {
        self.journal.current
    }

    /// The version some steps before the current one, or the first one there is.
    #[must_use]
    pub fn earlier(&self, steps: usize) -> Option<VersionId> {
        let line = self.journal.line(self.journal.current).skip(1);
        line.take(steps).last()
    }

    /// The version some steps after the current one on the way last taken, or its end.
    #[must_use]
    pub fn later(&self, steps: usize) -> Option<VersionId> {
        let next = |id: &VersionId| self.journal.versions.get(id)?.followed_by;
        std::iter::successors(next(&self.journal.current), next)
            .take(steps)
            .last()
    }

    /// Takes a new version that follows the current one. Versions that were undone stay beside
    /// it. Answers whether anything changed.
    pub fn change(
        &mut self,
        name: impl Into<String>,
        author: Author,
        document: Document,
        references: BTreeMap<Key, Reference>,
    ) -> Result<bool> {
        let is_same = document == *self.now.document && references == *self.now.references;
        if is_same {
            return Ok(false);
        }
        let next = Held {
            document: Arc::new(document),
            references: Arc::new(references),
        };
        self.push(name.into(), author, Some(self.journal.current), next)?;
        Ok(true)
    }

    /// Puts another version in the place of the current one, when that has the same author and
    /// nothing follows it; otherwise it follows like any change.
    pub fn amend(
        &mut self,
        name: impl Into<String>,
        author: Author,
        document: Document,
        references: BTreeMap<Key, Reference>,
    ) -> Result<bool> {
        let before = self.journal.clone();
        let is_own = self.at(before.current)?.author == author;
        if !is_own || self.journal.withdraw().is_none() {
            return self.change(name, author, document, references);
        }
        let next = Held {
            document: Arc::new(document),
            references: Arc::new(references),
        };
        let parent = Some(self.journal.current);
        let pushed = self.push(name.into(), author, parent, next);
        if pushed.is_err() {
            self.journal = before;
        }
        pushed.map(|()| true)
    }

    fn at(&self, id: VersionId) -> Result<&Version> {
        self.journal.versions.get(&id).ok_or(Error::NoEntry(id))
    }

    /// Goes to another version.
    pub fn travel(&mut self, to: VersionId) -> Result<()> {
        let version = self.at(to)?;
        let held = match self.held.get(&to) {
            Some(held) => held.clone(),
            None => Held {
                document: self.document_of(version)?,
                references: self.references_of(version)?,
            },
        };
        let mut journal = self.journal.clone();
        journal.go(to);
        self.store.write(&journal)?;
        self.journal = journal;
        self.hold(to, held);
        Ok(())
    }

    /// The document of any version.
    pub fn version(&self, at: VersionId) -> Result<Arc<Document>> {
        let version = self.at(at)?;
        match self.held.get(&at) {
            Some(held) => Ok(Arc::clone(&held.document)),
            None => self.document_of(version),
        }
    }

    /// The current document without what one version changed. Refuses when something later
    /// builds on that change.
    pub fn without(&self, id: VersionId) -> Result<Document> {
        let parent = self.at(id)?.parent.ok_or(Error::NothingBefore(id))?;
        let changes = compare(&*self.version(parent)?, &*self.version(id)?)?;
        Ok(self.now.document.apply(&changes.inverted())?)
    }

    /// The current document with one part as another version had it, and with the materials it
    /// shows that are gone by now.
    pub fn with_part_of(&self, id: VersionId, place: &PartRef) -> Result<Document> {
        let source = self.version(id)?;
        let part = source
            .parts_of(&place.owner)
            .and_then(|parts| parts.get(&place.part))
            .ok_or_else(|| Error::NoPart(id, place.clone()))?;
        let mut document = (*self.now.document).clone();
        for slot in &part.definition.materials {
            bring_material(&source, &mut document, &slot.material);
        }
        let parts = document
            .parts_mut(&place.owner)
            .ok_or_else(|| Error::NoOwner(place.owner.clone()))?;
        parts.insert(place.part.clone(), Arc::clone(part));
        Ok(document)
    }

    /// Writes the document to its file, or to a new one. A file that someone else changed is
    /// left alone unless `anyway`.
    pub fn save(&mut self, path: Option<&Path>, anyway: bool) -> Result<PathBuf> {
        let own = self.journal.path.clone();
        let path = path
            .map(Path::to_path_buf)
            .or_else(|| own.clone())
            .ok_or(Error::NoFile)?;
        let overwrite = match (own.as_ref() == Some(&path), self.saved) {
            _ if anyway => Overwrite::Anything,
            (true, Some(saved)) => Overwrite::Unchanged(saved),
            _ => Overwrite::Never,
        };
        let digest = self.now.document.save(&path, overwrite)?;
        self.saved = Some(digest);
        self.journal.path = Some(path.clone());
        self.store.write(&self.journal)?;
        Ok(path)
    }

    fn hold(&mut self, at: VersionId, held: Held) {
        self.now = held.clone();
        self.held.insert(at, held);
        while self.held.len() > HELD {
            let far = |id: &VersionId| id.abs_diff(at);
            let Some(farthest) = self.held.keys().copied().max_by_key(far) else {
                return;
            };
            self.held.remove(&farthest);
        }
    }

    /// Writes a version down and shows it. Nothing changes when that fails.
    fn push(
        &mut self,
        name: String,
        author: Author,
        parent: Option<VersionId>,
        held: Held,
    ) -> Result<()> {
        let (fingerprint, references) = self.stored(&held)?;
        let mut journal = self.journal.clone();
        let id = journal.add(Version {
            name,
            author,
            made_at: rikka_types::unix_seconds(),
            parent,
            followed_by: None,
            fingerprint,
            references,
        });
        journal.forget_beyond(MOST_VERSIONS);
        self.store.write(&journal)?;
        self.held.retain(|id, _| journal.versions.contains_key(id));
        self.journal = journal;
        self.hold(id, held);
        Ok(())
    }

    fn stored(&self, held: &Held) -> Result<(Digest, BTreeMap<Key, Hung>)> {
        let pieces = held.document.pieces()?;
        for (digest, bytes) in pieces.entries.values() {
            self.store.put(digest, bytes)?;
        }
        let mut references = BTreeMap::new();
        for (key, reference) in held.references.iter() {
            let picture = Digest::from_bytes(&reference.bytes);
            self.store.put(&picture, &reference.bytes)?;
            references.insert(
                key.clone(),
                Hung {
                    name: reference.name.clone(),
                    picture,
                    size: reference.size,
                    view: reference.view,
                },
            );
        }
        Ok((pieces.fingerprint, references))
    }

    fn document_of(&self, version: &Version) -> Result<Arc<Document>> {
        let loaded = Document::from_pieces(version.fingerprint, |digest| self.store.get(digest))?;
        Ok(Arc::new(loaded.document))
    }

    fn references_of(&self, version: &Version) -> Result<References> {
        let references = version.references.iter().map(|(key, hung)| {
            let reference = Reference {
                name: hung.name.clone(),
                bytes: self.store.get(&hung.picture)?.into(),
                size: hung.size,
                view: hung.view,
            };
            Ok((key.clone(), reference))
        });
        references.collect::<Result<_>>().map(Arc::new)
    }

    fn sweep(&self) {
        if let Err(error) = self.store.sweep(&self.journal) {
            tracing::warn!(%error, "failed to clear old history");
        }
    }
}

fn bring_material(source: &Document, document: &mut Document, material: &ElementRef) {
    let Scope::Owner(owner) = &material.scope else {
        return;
    };
    let Some(held) = source
        .materials_of(owner)
        .and_then(|held| held.materials.get(&material.key))
    else {
        return;
    };
    match document.materials_mut(owner) {
        Some(known) if !known.materials.contains_key(&material.key) => {
            known.materials.insert(material.key.clone(), held.clone());
        }
        _ => return,
    }
    for image in held.images() {
        let image = image.resolved(&material.scope);
        let Scope::Owner(owner) = &image.scope else {
            continue;
        };
        let bytes = source
            .materials_of(owner)
            .and_then(|held| held.images.get(&image.key));
        if let (Some(bytes), Some(known)) = (bytes, document.materials_mut(owner)) {
            known
                .images
                .entry(image.key.clone())
                .or_insert_with(|| bytes.clone());
        }
    }
}
