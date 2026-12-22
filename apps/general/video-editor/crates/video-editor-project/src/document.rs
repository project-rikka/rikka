use std::collections::VecDeque;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};

use crate::edit::{Action, Applied, Edit};
use crate::error::Result;
use crate::file;
use crate::project::Project;

const REMEMBERED: usize = 500;

static NEXT_DOCUMENT: AtomicU64 = AtomicU64::new(0);

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Change {
    Edit(Action),
    Named(Arc<str>),
}

/// Where a document's history stood at one moment.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Trail {
    document: u64,
    revision: u64,
}

/// What happened to a document after a [`Trail`] was taken.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Since {
    Made(Vec<Change>),
    Moved,
    Replaced,
}

#[derive(Clone, Debug)]
struct Entry {
    change: Change,
    project: Arc<Project>,
    revision: u64,
}

#[derive(Clone, Debug)]
pub struct Document {
    serial: u64,
    project: Arc<Project>,
    revision: u64,
    counted: u64,
    past: VecDeque<Entry>,
    future: Vec<Entry>,
    saved: Option<u64>,
    path: Option<PathBuf>,
}

impl Default for Document {
    fn default() -> Document {
        Document::new()
    }
}

impl Document {
    #[must_use]
    pub fn new() -> Document {
        Document::holding(Project::new(), None)
    }

    pub fn open(path: impl Into<PathBuf>) -> Result<Document> {
        let path = path.into();
        let project = file::read(&path)?;
        Ok(Document::holding(project, Some(path)))
    }

    fn holding(project: Project, path: Option<PathBuf>) -> Document {
        Document {
            serial: NEXT_DOCUMENT.fetch_add(1, Ordering::Relaxed),
            project: Arc::new(project),
            revision: 0,
            counted: 0,
            past: VecDeque::new(),
            future: Vec::new(),
            saved: Some(0),
            path,
        }
    }

    #[must_use]
    pub fn project(&self) -> &Arc<Project> {
        &self.project
    }

    #[must_use]
    pub fn path(&self) -> Option<&Path> {
        self.path.as_deref()
    }

    #[must_use]
    pub fn revision(&self) -> u64 {
        self.revision
    }

    #[must_use]
    pub fn is_modified(&self) -> bool {
        self.saved != Some(self.revision)
    }

    pub fn apply(&mut self, edit: &Edit) -> Result<Applied> {
        let (project, applied) = self.project.apply(edit)?;
        self.record(project, Change::Edit(edit.action()));
        Ok(applied)
    }

    pub fn commit(&mut self, project: Project, name: &str) -> bool {
        self.record(project, Change::Named(Arc::from(name)))
    }

    fn record(&mut self, project: Project, change: Change) -> bool {
        if project == *self.project {
            return false;
        }
        self.counted += 1;
        let before = Entry {
            change,
            project: std::mem::replace(&mut self.project, Arc::new(project)),
            revision: std::mem::replace(&mut self.revision, self.counted),
        };
        self.past.push_back(before);
        if self.past.len() > REMEMBERED {
            self.past.pop_front();
        }
        self.future.clear();
        true
    }

    pub fn amend(&mut self, edit: &Edit) -> Result<Applied> {
        if self.past.is_empty() {
            return self.apply(edit);
        }
        let (project, applied) = self.project.apply(edit)?;
        if project == *self.project {
            return Ok(applied);
        }
        self.counted += 1;
        self.project = Arc::new(project);
        self.revision = self.counted;
        self.future.clear();
        Ok(applied)
    }

    #[must_use]
    pub fn trail(&self) -> Trail {
        Trail {
            document: self.serial,
            revision: self.revision,
        }
    }

    /// The changes made after `trail`, or nothing when the document stands where it did.
    #[must_use]
    pub fn since(&self, trail: &Trail) -> Option<Since> {
        if self.serial != trail.document {
            return Some(Since::Replaced);
        }
        if self.revision == trail.revision {
            return None;
        }
        let from = self
            .past
            .iter()
            .position(|entry| entry.revision == trail.revision);
        Some(match from {
            Some(from) => Since::Made(
                self.past
                    .iter()
                    .skip(from)
                    .map(|entry| entry.change.clone())
                    .collect(),
            ),
            None => Since::Moved,
        })
    }

    #[must_use]
    pub fn past(&self) -> Vec<&Change> {
        self.past.iter().map(|entry| &entry.change).collect()
    }

    #[must_use]
    pub fn undoable(&self) -> Option<&Change> {
        self.past.back().map(|entry| &entry.change)
    }

    #[must_use]
    pub fn redoable(&self) -> Option<&Change> {
        self.future.last().map(|entry| &entry.change)
    }

    pub fn undo(&mut self) -> Option<Change> {
        let entry = self.past.pop_back()?;
        let change = entry.change.clone();
        let after = self.exchange(entry);
        self.future.push(after);
        Some(change)
    }

    pub fn redo(&mut self) -> Option<Change> {
        let entry = self.future.pop()?;
        let change = entry.change.clone();
        let before = self.exchange(entry);
        self.past.push_back(before);
        Some(change)
    }

    fn exchange(&mut self, entry: Entry) -> Entry {
        Entry {
            change: entry.change,
            project: std::mem::replace(&mut self.project, entry.project),
            revision: std::mem::replace(&mut self.revision, entry.revision),
        }
    }

    pub fn saved(&mut self, path: PathBuf, revision: u64) {
        self.path = Some(path);
        self.saved = Some(revision);
    }
}
