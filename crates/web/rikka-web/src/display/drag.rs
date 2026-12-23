use std::sync::Arc;

use rikka_clipboard::Offer;
use rikka_engine_protocol::messages::{
    DragActions, DragDropped, DragEntered, DragLeft, DragMoved, Modifiers, Point, TransferData,
    to_engine,
};
use rikka_engine_protocol::{MAX_DESCRIPTORS, Packet, memory, messages::FromEngine};
use rikka_sync::Mutex;
use rikka_ui::DragOffer;

use crate::display::view::{View, ViewShared};

pub(crate) fn read_offer(data: Vec<TransferData>, packet: &Packet<FromEngine>) -> Offer {
    data.into_iter().fold(Offer::new(), |offer, entry| {
        let file = packet
            .descriptors
            .get(entry.fd as usize)
            .and_then(Option::as_ref);
        match file.map(memory::read) {
            Some(Ok(data)) => offer.with(entry.mime_type, data),
            Some(Err(error)) => {
                tracing::warn!(%error, mime = entry.mime_type, "failed to read engine data");
                offer
            }
            None => offer,
        }
    })
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Hover {
    pub(crate) position: Point,
    pub(crate) modifiers: Modifiers,
}

#[derive(Debug)]
enum Stage {
    Reading,
    Inside,
    Left,
    Dropped,
}

#[derive(Debug)]
struct Progress {
    stage: Stage,
    hover: Hover,
}

#[derive(Debug)]
pub(crate) struct IncomingDrag {
    view: View,
    actions: DragActions,
    progress: Arc<Mutex<Progress>>,
}

impl IncomingDrag {
    pub(crate) fn enter(
        view: &View,
        offer: DragOffer,
        actions: DragActions,
        hover: Hover,
    ) -> IncomingDrag {
        let progress = Arc::new(Mutex::new(Progress {
            stage: Stage::Reading,
            hover,
        }));
        let entering = Arc::clone(&progress);
        let shared = Arc::downgrade(view.shared());
        let hub = Arc::clone(view.hub());
        let spawned = std::thread::Builder::new()
            .name("rikka-web-drop".into())
            .spawn(move || {
                let (data, files) = gather(&offer);
                let Some(view) = shared.upgrade().and_then(|shared| opened(&shared)) else {
                    return;
                };
                let mut progress = entering.lock();
                if matches!(progress.stage, Stage::Left) {
                    return;
                }
                let Hover {
                    position,
                    modifiers,
                } = progress.hover;
                hub.send_with(
                    to_engine::Message::DragEntered(DragEntered {
                        view,
                        position: Some(position),
                        actions: Some(actions),
                        modifiers: Some(modifiers),
                        data,
                    }),
                    files,
                );
                match progress.stage {
                    Stage::Dropped => hub.send(dropped(view, modifiers)),
                    _ => progress.stage = Stage::Inside,
                }
            });
        if let Err(error) = spawned {
            tracing::warn!(%error, "failed to read dragged data");
        }
        IncomingDrag {
            view: view.clone(),
            actions,
            progress,
        }
    }

    pub(crate) fn hover(&self, hover: Hover) {
        let mut progress = self.progress.lock();
        progress.hover = hover;
        if matches!(progress.stage, Stage::Inside) {
            self.view.send(|view| {
                to_engine::Message::DragMoved(DragMoved {
                    view,
                    position: Some(hover.position),
                    actions: Some(self.actions),
                    modifiers: Some(hover.modifiers),
                })
            });
        }
    }

    pub(crate) fn leave(self) {
        let mut progress = self.progress.lock();
        if matches!(progress.stage, Stage::Inside) {
            self.view
                .send(|view| to_engine::Message::DragLeft(DragLeft { view }));
        }
        progress.stage = Stage::Left;
    }

    pub(crate) fn drop_here(self, hover: Hover) {
        self.hover(hover);
        let mut progress = self.progress.lock();
        if matches!(progress.stage, Stage::Inside) {
            self.view.send(|view| dropped(view, hover.modifiers));
        }
        progress.stage = Stage::Dropped;
    }
}

fn opened(shared: &Arc<ViewShared>) -> Option<u32> {
    shared.state().id
}

fn dropped(view: u32, modifiers: Modifiers) -> to_engine::Message {
    to_engine::Message::DragDropped(DragDropped {
        view,
        modifiers: Some(modifiers),
    })
}

fn gather(offer: &DragOffer) -> (Vec<TransferData>, Vec<std::os::fd::OwnedFd>) {
    let mut data = Vec::new();
    let mut files = Vec::new();
    for mime in offer.mimes().iter().take(MAX_DESCRIPTORS - 1) {
        let Some(bytes) = offer.read(mime) else {
            continue;
        };
        match memory::write(&bytes) {
            Ok(file) => {
                data.push(TransferData {
                    mime_type: mime.clone(),
                    fd: u32::try_from(files.len()).unwrap_or(u32::MAX),
                });
                files.push(file);
            }
            Err(error) => tracing::warn!(%error, "failed to hand over dragged data"),
        }
    }
    (data, files)
}
