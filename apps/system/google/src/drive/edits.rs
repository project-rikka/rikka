use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::time::Duration;

use futures_channel::mpsc::unbounded;
use google_drive::File;
use rikka_app::prelude::*;
use rikka_watch::{ChangeKind, Event, Reach, Watcher};

use crate::drive::DriveState;
use crate::drive::transfer::{Job, OPENED_BUDGET};

const CHANGES: &str = "google-drive-edits";
const SETTLE: &str = "google-drive-edit-settle";
const SETTLE_AFTER: Duration = Duration::from_millis(1500);

#[derive(Debug, Default)]
pub(super) struct Edits {
    watcher: Option<Watcher>,
    opened: HashMap<PathBuf, File>,
    settling: HashSet<PathBuf>,
}

impl Edits {
    pub(super) fn file(&self, path: &Path) -> Option<&File> {
        self.opened.get(path)
    }

    pub(super) fn is_settling(&self, locker: &str) -> bool {
        self.settling.iter().any(|path| {
            self.opened
                .get(path)
                .is_some_and(|file| file.sealed_by() == Some(locker))
        })
    }

    pub(super) fn saved(&mut self, path: PathBuf, file: File) {
        self.opened.insert(path, file);
    }

    pub(super) fn forget_locker(&mut self, locker: &str) {
        self.forget(|_, file| file.sealed_by() == Some(locker));
    }

    fn forget_in(&mut self, folders: &[PathBuf]) {
        self.forget(|path, _| {
            path.parent()
                .is_some_and(|folder| folders.iter().any(|pruned| pruned == folder))
        });
    }

    fn forget(&mut self, forgotten: impl Fn(&Path, &File) -> bool) {
        let forgotten: Vec<PathBuf> = self
            .opened
            .iter()
            .filter(|(path, file)| forgotten(path, file))
            .map(|(path, _)| path.clone())
            .collect();
        for path in forgotten {
            self.opened.remove(&path);
            if let (Some(watcher), Some(folder)) = (&self.watcher, path.parent()) {
                watcher.unwatch(folder);
            }
        }
    }
}

impl DriveState {
    pub(super) fn prune_opened(&mut self) {
        let Some(session) = &self.session else {
            return;
        };
        let shelf = session.shelf.clone();
        spawn_blocking(
            move || shelf.prune_opened(OPENED_BUDGET),
            |drive: &mut DriveState, pruned: google_drive::Result<Vec<PathBuf>>| {
                match pruned {
                    Ok(folders) => drive.edits.forget_in(&folders),
                    Err(error) => tracing::warn!("failed to prune opened Drive files: {error}"),
                }
                skip_view();
            },
        );
    }

    pub(super) fn follow_edits(&mut self, path: PathBuf, file: File) {
        let Some(folder) = path.parent().map(Path::to_owned) else {
            return;
        };
        if self.edits.watcher.is_none() {
            let (changes, changed) = unbounded();
            let spawned = Watcher::spawn(move |event| {
                if let Event::Changed(change) = event
                    && matches!(
                        change.kind,
                        ChangeKind::Written | ChangeKind::Created | ChangeKind::Modified
                    )
                {
                    let _ = changes.unbounded_send(change.path);
                }
            });
            match spawned {
                Ok(watcher) => self.edits.watcher = Some(watcher),
                Err(error) => {
                    tracing::warn!("failed to watch opened Drive files: {error}");
                    return;
                }
            }
            stream_keyed(CHANGES, changed, DriveState::edited);
        }
        if let Some(watcher) = &self.edits.watcher
            && let Err(error) = watcher.watch(&folder, Reach::Contents)
        {
            tracing::warn!("failed to watch {}: {error}", folder.display());
            return;
        }
        self.edits.opened.insert(path, file);
    }

    fn edited(&mut self, path: PathBuf) {
        skip_view();
        if self.edits.file(&path).is_none() {
            return;
        }
        self.edits.settling.insert(path.clone());
        after_keyed(
            (SETTLE, path.clone()),
            SETTLE_AFTER,
            move |drive: &mut DriveState| drive.settled_edit(&path),
        );
    }

    fn settled_edit(&mut self, path: &Path) {
        self.edits.settling.remove(path);
        let queued = self
            .queue
            .iter()
            .any(|job| matches!(job, Job::Save { path: saving, .. } if saving == path));
        let Some(file) = self.edits.file(path).cloned().filter(|_| !queued) else {
            return skip_view();
        };
        self.enqueue(Job::Save {
            file: Box::new(file),
            path: path.to_owned(),
        });
    }
}
