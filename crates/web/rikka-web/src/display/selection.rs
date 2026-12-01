use std::fs::File;
use std::io::Write;
use std::os::fd::OwnedFd;
use std::sync::Arc;

use rikka_clipboard::{Clipboard, Selection};
use rikka_gecko_protocol::display::{EmbedderMessage, SelectionKind};

use crate::display::hub::Hub;

const KINDS: [SelectionKind; 2] = [SelectionKind::Clipboard, SelectionKind::Primary];

fn selection_of(kind: SelectionKind) -> Selection {
    match kind {
        SelectionKind::Clipboard => Selection::Clipboard,
        SelectionKind::Primary => Selection::Primary,
    }
}

fn kind_of(selection: Selection) -> SelectionKind {
    match selection {
        Selection::Clipboard => SelectionKind::Clipboard,
        Selection::Primary => SelectionKind::Primary,
    }
}

fn slot(kind: SelectionKind) -> usize {
    match kind {
        SelectionKind::Clipboard => 0,
        SelectionKind::Primary => 1,
    }
}

pub(crate) struct Selections {
    clipboard: Option<Clipboard>,
    owned: [Option<u32>; 2],
}

impl Selections {
    pub(crate) fn start(clipboard: Option<Clipboard>, hub: &Arc<Hub>) -> Selections {
        let Some(clipboard) = clipboard else {
            return Selections {
                clipboard: None,
                owned: [None; 2],
            };
        };
        let watcher = Arc::clone(hub);
        let watched = clipboard.watch(move |change| {
            if change.is_ours() {
                return;
            }
            watcher.send(EmbedderMessage::Selection {
                kind: kind_of(change.selection()),
                mimes: change.mime_types().to_vec(),
            });
        });
        if let Err(error) = watched {
            tracing::warn!(%error, "failed to watch the session clipboard for the engine");
        }
        for kind in KINDS {
            match clipboard.mime_types(selection_of(kind)) {
                Ok(mimes) => hub.send(EmbedderMessage::Selection { kind, mimes }),
                Err(error) => tracing::warn!(%error, ?kind, "failed to read the session selection"),
            }
        }
        Selections {
            clipboard: Some(clipboard),
            owned: [None; 2],
        }
    }

    pub(crate) fn offer(
        &mut self,
        hub: &Arc<Hub>,
        kind: SelectionKind,
        serial: u32,
        mimes: Vec<String>,
    ) {
        let Some(clipboard) = self.clipboard.as_ref() else {
            return;
        };
        self.owned[slot(kind)] = Some(serial);
        let requests = Arc::clone(hub);
        let published = clipboard.publish_deferred(selection_of(kind), mimes, move |mime, fd| {
            requests.send(EmbedderMessage::SelectionSend {
                kind,
                serial,
                mime: mime.to_owned(),
                fd,
            });
        });
        if let Err(error) = published {
            tracing::warn!(%error, ?kind, "failed to publish the engine selection");
        }
    }

    pub(crate) fn clear(&mut self, kind: SelectionKind, serial: u32) {
        if self.owned[slot(kind)] != Some(serial) {
            return;
        }
        self.owned[slot(kind)] = None;
        if let Some(clipboard) = self.clipboard.as_ref()
            && let Err(error) = clipboard.withdraw(selection_of(kind))
        {
            tracing::warn!(%error, ?kind, "failed to withdraw the engine selection");
        }
    }

    pub(crate) fn read(&self, kind: SelectionKind, mime: String, fd: OwnedFd) {
        let Some(clipboard) = self.clipboard.as_ref().map(Clipboard::share) else {
            return;
        };
        let spawned = std::thread::Builder::new()
            .name("rikka-web-paste".into())
            .spawn(move || {
                let data = match clipboard.read(selection_of(kind), &mime) {
                    Ok(data) => data,
                    Err(error) => {
                        tracing::debug!(%error, "failed to read the session selection");
                        return;
                    }
                };
                if let Err(error) = File::from(fd).write_all(&data) {
                    tracing::debug!(%error, "engine closed the paste pipe");
                }
            });
        if let Err(error) = spawned {
            tracing::warn!(%error, "failed to start a paste");
        }
    }

    pub(crate) fn withdraw_all(&mut self) {
        let Some(clipboard) = self.clipboard.as_ref() else {
            return;
        };
        for kind in KINDS {
            if self.owned[slot(kind)].take().is_some()
                && let Err(error) = clipboard.withdraw(selection_of(kind))
            {
                tracing::warn!(%error, ?kind, "failed to withdraw the engine selection");
            }
        }
    }
}
