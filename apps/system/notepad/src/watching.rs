use std::collections::HashMap;
use std::path::{Path, PathBuf};

use rikka_app::Sender;
use rikka_watch::{ChangeKind, Event, Reach, Watcher};

use crate::notepad::Notepad;

pub(crate) struct Watching {
    sender: Sender<Notepad>,
    watcher: Option<Watcher>,
    folders: HashMap<PathBuf, Folder>,
}

#[derive(Default)]
struct Folder {
    files: usize,
    registered: bool,
}

impl Watching {
    pub(crate) fn new(sender: Sender<Notepad>) -> Watching {
        Watching {
            sender,
            watcher: None,
            folders: HashMap::new(),
        }
    }

    pub(crate) fn watch(&mut self, file: &Path) {
        let Some(folder) = file.parent() else {
            return;
        };
        let known = self.folders.entry(folder.to_path_buf()).or_default();
        known.files += 1;
        if known.registered {
            return;
        }
        let Some(watcher) = self.watcher() else {
            return;
        };
        match watcher.watch(folder, Reach::Contents) {
            Ok(()) => {
                if let Some(known) = self.folders.get_mut(folder) {
                    known.registered = true;
                }
            }
            Err(error) => {
                tracing::warn!(%error, folder = %folder.display(), "failed to watch folder");
            }
        }
    }

    pub(crate) fn unwatch(&mut self, file: &Path) {
        let Some(folder) = file.parent() else {
            return;
        };
        let Some(known) = self.folders.get_mut(folder) else {
            return;
        };
        known.files -= 1;
        if known.files > 0 {
            return;
        }
        let registered = known.registered;
        self.folders.remove(folder);
        if registered && let Some(watcher) = &self.watcher {
            watcher.unwatch(folder);
        }
    }

    fn watcher(&mut self) -> Option<&Watcher> {
        if self.watcher.is_none() {
            match Watcher::spawn(sink(self.sender.clone())) {
                Ok(watcher) => self.watcher = Some(watcher),
                Err(error) => {
                    tracing::warn!(%error, "failed to start file watcher");
                    return None;
                }
            }
        }
        self.watcher.as_ref()
    }
}

fn sink(sender: Sender<Notepad>) -> impl FnMut(Event) + Send + 'static {
    move |event| {
        let touched = match event {
            Event::Changed(change) if alters_contents(change.kind) => Some(change.path),
            Event::Changed(_) => return,
            Event::Lost => None,
        };
        let _ = sender.send(move |notepad: &mut Notepad| notepad.disk_touched(touched.as_deref()));
    }
}

fn alters_contents(kind: ChangeKind) -> bool {
    match kind {
        ChangeKind::Created
        | ChangeKind::Removed
        | ChangeKind::Modified
        | ChangeKind::Written
        | ChangeKind::Metadata => true,
        ChangeKind::Opened | ChangeKind::Closed => false,
    }
}
