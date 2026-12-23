use std::fs::File;
use std::io::Write;
use std::os::fd::OwnedFd;

use rikka_clipboard::{Clipboard, Selection};
use rikka_compositor_selection::{
    SelectionEvent, SelectionHost, SelectionKind, Selections, SendSelection, Source,
    clear_selection, request_data, set_compositor_selection,
};

use crate::host::Host;
use crate::order::Order;

const PASTE_THREAD: &str = "rikka-embed-paste";

impl SelectionHost for Host {
    fn selections(&mut self) -> &mut Selections {
        &mut self.selections
    }

    fn send_selection(&mut self, request: SendSelection) {
        let Some(clipboard) = self.clipboard.as_ref().map(Clipboard::share) else {
            return;
        };
        let spawned = std::thread::Builder::new()
            .name(PASTE_THREAD.to_owned())
            .spawn(move || {
                let read = clipboard.read(session_selection(request.kind), &request.mime_type);
                match read {
                    Ok(data) => {
                        if let Err(error) = File::from(request.fd).write_all(&data) {
                            tracing::debug!(%error, "an embedded window stopped a paste");
                        }
                    }
                    Err(error) => tracing::debug!(%error, "failed to read the session clipboard"),
                }
            });
        if let Err(error) = spawned {
            tracing::warn!(%error, "failed to start a paste");
        }
    }

    fn selection_event(&mut self, event: SelectionEvent) {
        if let SelectionEvent::Changed { kind, .. } = event {
            self.selection_changed(kind);
        }
    }
}

impl Host {
    pub(super) fn follow_clipboard(&mut self) {
        let Some(clipboard) = &self.clipboard else {
            return;
        };
        let shared = std::sync::Arc::downgrade(&self.shared);
        let watched = clipboard.watch(move |change| {
            if !change.is_ours()
                && let Some(shared) = shared.upgrade()
            {
                shared.order(Order::Offered {
                    kind: embedded_kind(change.selection()),
                    mime_types: change.mime_types().to_vec(),
                });
            }
        });
        if let Err(error) = watched {
            tracing::warn!(%error, "failed to follow the session clipboard");
        }
        for kind in SelectionKind::ALL {
            match clipboard.mime_types(session_selection(kind)) {
                Ok(mime_types) => self.shared.order(Order::Offered { kind, mime_types }),
                Err(error) => tracing::warn!(%error, "failed to read the session clipboard"),
            }
        }
    }

    pub(super) fn offered(&mut self, kind: SelectionKind, mime_types: Vec<String>) {
        let seat = self.seat;
        if mime_types.is_empty() {
            return clear_selection(self, seat, kind);
        }
        let mime_types = mime_types.into_iter().map(String::into_boxed_str).collect();
        if let Err(error) = set_compositor_selection(self, seat, kind, mime_types) {
            tracing::warn!(%error, "failed to offer the session clipboard");
        }
    }

    pub(super) fn deliver(&mut self, kind: SelectionKind, mime_type: String, fd: OwnedFd) {
        let seat = self.seat;
        if let Err(error) = request_data(self, seat, kind, mime_type, fd) {
            tracing::debug!(%error, "an embedded window no longer offers its data");
        }
    }

    fn selection_changed(&mut self, kind: SelectionKind) {
        let Some(clipboard) = &self.clipboard else {
            return;
        };
        let selection = session_selection(kind);
        let published = match self.selections.current(self.seat, kind) {
            Some(current) if matches!(current.source, Source::Client(_)) => {
                let mime_types = current.mime_types.iter().map(ToString::to_string).collect();
                let shared = std::sync::Arc::downgrade(&self.shared);
                clipboard.publish_deferred(selection, mime_types, move |mime_type, fd| {
                    if let Some(shared) = shared.upgrade() {
                        shared.order(Order::Deliver {
                            kind,
                            mime_type: mime_type.to_owned(),
                            fd,
                        });
                    }
                })
            }
            Some(_) => Ok(()),
            None => clipboard.withdraw(selection),
        };
        if let Err(error) = published {
            tracing::warn!(%error, "failed to publish an embedded window's selection");
        }
    }
}

fn session_selection(kind: SelectionKind) -> Selection {
    match kind {
        SelectionKind::Clipboard => Selection::Clipboard,
        SelectionKind::Primary => Selection::Primary,
    }
}

fn embedded_kind(selection: Selection) -> SelectionKind {
    match selection {
        Selection::Clipboard => SelectionKind::Clipboard,
        Selection::Primary => SelectionKind::Primary,
    }
}
