use std::collections::HashMap;
use std::path::{Path, PathBuf};

use rikka_app::Sender;
use rikka_watch::{ChangeKind, Event, Reach, Watcher};

use crate::notepad::Notepad;

pub(crate) struct Watching {
    sender: Sender<Notepad>,
    watcher: Option<Watcher>,
    folders: HashMap<PathBuf, usize>,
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
        let count = self.folders.entry(folder.to_path_buf()).or_default();
        *count += 1;
        if *count > 1 {
            return;
        }
        let Some(watcher) = self.watcher() else {
            return;
        };
        if let Err(error) = watcher.watch(folder, Reach::Contents) {
            tracing::warn!(%error, folder = %folder.display(), "failed to watch folder");
        }
    }

    pub(crate) fn unwatch(&mut self, file: &Path) {
        let Some(folder) = file.parent() else {
            return;
        };
        let Some(count) = self.folders.get_mut(folder) else {
            return;
        };
        *count -= 1;
        if *count > 0 {
            return;
        }
        self.folders.remove(folder);
        if let Some(watcher) = &self.watcher {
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
