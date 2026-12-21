use std::collections::HashSet;
use std::sync::{Arc, mpsc};

use files_core::Location;
use files_vfs::Task as Job;
use rikka_clipboard::Offer;
use rikka_sync::Mutex;
use rikka_ui::{Selection, Watchers};

use crate::listing;

const READER: &str = "rikka-files-clipboard";

struct CopiedFiles {
    items: Vec<Location>,
    cut: bool,
}

#[derive(Debug, Default)]
pub(crate) struct CutFiles {
    items: Mutex<HashSet<Location>>,
    painters: Watchers,
}

impl CutFiles {
    pub(crate) fn follow() -> Arc<CutFiles> {
        let cut = Arc::new(CutFiles::default());
        let (changed, changes) = mpsc::channel();
        let watched = rikka_ui::clipboard::watch(move |selection| {
            if selection == Selection::Clipboard {
                changed.send(()).ok();
            }
        });
        if let Err(error) = watched {
            tracing::warn!(%error, "failed to watch the clipboard");
        }
        let reader = Arc::clone(&cut);
        let spawned = std::thread::Builder::new()
            .name(READER.to_owned())
            .spawn(move || {
                reader.adopt(cut_items());
                while changes.recv().is_ok() {
                    while changes.try_recv().is_ok() {}
                    reader.adopt(cut_items());
                }
            });
        if let Err(error) = spawned {
            tracing::warn!(%error, "failed to start the clipboard reader");
        }
        cut
    }

    pub(crate) fn holds(&self, at: &Location) -> bool {
        self.painters.watch_current();
        self.items.lock().contains(at)
    }

    fn adopt(&self, items: HashSet<Location>) {
        {
            let mut held = self.items.lock();
            if *held == items {
                return;
            }
            *held = items;
        }
        self.painters.repaint();
    }
}

pub(crate) fn publish(items: &[Location], cut: bool) {
    if items.is_empty() {
        return;
    }
    if let Err(error) = rikka_ui::clipboard::publish(offer(items, cut)) {
        tracing::warn!(%error, "failed to copy files to clipboard");
    }
}

pub(crate) fn publish_text(text: &str) {
    if let Err(error) = rikka_ui::clipboard::publish(Offer::text(text)) {
        tracing::warn!(%error, "failed to copy text to clipboard");
    }
}

pub(crate) fn holds_files() -> bool {
    rikka_ui::clipboard::has_files()
}

pub(crate) fn paste(into: Location) -> Option<Job> {
    let clipboard_files = clipboard_files()?;
    if clipboard_files.cut {
        rikka_ui::clipboard::publish(Offer::new()).ok();
    }
    let sources = clipboard_files.items;
    Some(match clipboard_files.cut {
        true => Job::Move { sources, into },
        false => Job::Copy { sources, into },
    })
}

fn cut_items() -> HashSet<Location> {
    clipboard_files()
        .filter(|files| files.cut)
        .map(|files| files.items.into_iter().collect())
        .unwrap_or_default()
}

fn clipboard_files() -> Option<CopiedFiles> {
    let files = rikka_ui::clipboard::files()?;
    let items: Vec<Location> = files
        .uris
        .iter()
        .filter_map(|uri| Location::parse(uri))
        .collect();
    (!items.is_empty()).then_some(CopiedFiles {
        items,
        cut: files.cut,
    })
}

fn offer(items: &[Location], cut: bool) -> Offer {
    let transferred = listing::transferred(items);
    let uris: Vec<&str> = transferred.uris.iter().map(String::as_str).collect();
    Offer::files(&uris, cut).with_text(transferred.text)
}
