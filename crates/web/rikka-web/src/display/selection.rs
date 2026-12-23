use std::os::fd::OwnedFd;
use std::sync::Arc;

use rikka_clipboard::{Clipboard, Offer, Selection};
use rikka_engine_protocol::memory;
use rikka_engine_protocol::messages::{SelectionData, SelectionOffered, to_engine};

use crate::display::hub::Hub;

const SELECTIONS: [Selection; 2] = [Selection::Clipboard, Selection::Primary];

pub(crate) struct Selections {
    clipboard: Option<Clipboard>,
}

impl Selections {
    pub(crate) fn start(clipboard: Option<Clipboard>, hub: &Arc<Hub>) -> Selections {
        let Some(clipboard) = clipboard else {
            return Selections { clipboard: None };
        };
        let watcher = Arc::clone(hub);
        let watched = clipboard.watch(move |change| {
            if !change.is_ours() {
                offered(&watcher, change.selection(), change.mime_types().to_vec());
            }
        });
        if let Err(error) = watched {
            tracing::warn!(%error, "failed to watch the session clipboard for the engine");
        }
        for selection in SELECTIONS {
            match clipboard.mime_types(selection) {
                Ok(mimes) => offered(hub, selection, mimes),
                Err(error) => {
                    tracing::warn!(%error, ?selection, "failed to read the session selection");
                }
            }
        }
        Selections {
            clipboard: Some(clipboard),
        }
    }

    pub(crate) fn publish(&self, primary: bool, offer: Offer) {
        let selection = selection_of(primary);
        if let Some(clipboard) = self.clipboard.as_ref()
            && let Err(error) = clipboard.publish(selection, offer)
        {
            tracing::warn!(%error, ?selection, "failed to publish the engine's selection");
        }
    }

    pub(crate) fn read(&self, hub: &Arc<Hub>, request: u32, primary: bool, mime: String) {
        let clipboard = self.clipboard.as_ref().map(Clipboard::share);
        let hub = Arc::clone(hub);
        let answering = Arc::clone(&hub);
        let spawned = std::thread::Builder::new()
            .name("rikka-web-paste".into())
            .spawn(move || {
                let data = clipboard.and_then(|clipboard| {
                    clipboard
                        .read(selection_of(primary), &mime)
                        .inspect_err(|error| {
                            tracing::debug!(%error, "failed to read the session selection");
                        })
                        .ok()
                });
                let file = data.and_then(|data| {
                    memory::write(&data)
                        .inspect_err(|error| {
                            tracing::warn!(%error, "failed to hand over the session selection");
                        })
                        .ok()
                });
                answer(&hub, request, file);
            });
        if let Err(error) = spawned {
            tracing::warn!(%error, "failed to start a paste");
            answer(&answering, request, None);
        }
    }
}

fn selection_of(primary: bool) -> Selection {
    match primary {
        true => Selection::Primary,
        false => Selection::Clipboard,
    }
}

fn offered(hub: &Hub, selection: Selection, mime_types: Vec<String>) {
    hub.send(to_engine::Message::SelectionOffered(SelectionOffered {
        primary: selection == Selection::Primary,
        mime_types,
    }));
}

fn answer(hub: &Hub, request: u32, file: Option<OwnedFd>) {
    hub.send_with(
        to_engine::Message::SelectionData(SelectionData {
            request,
            fd: file.is_some().then_some(0),
        }),
        file,
    );
}
