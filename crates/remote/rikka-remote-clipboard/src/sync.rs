use std::convert::Infallible;
use std::sync::Arc;
use std::time::Duration;

use rikka_clipboard::{Change, Clipboard, PNG, Selection, text_mime};
use rikka_remote_wire::{
    CLIPBOARD_PNG, CLIPBOARD_TEXT, ClipboardContent, ClipboardEntry, ClipboardMessage,
    LONGEST_CLIPBOARD_DATA, LONGEST_INLINE_CLIPBOARD,
};
use rikka_worker::{CommandReceiver, CommandSender, Worker, command_channel};

use crate::peer::Peer;

const THREAD: &str = "rikka-remote-clipboard";

#[derive(Debug)]
pub enum Outgoing {
    Message(ClipboardMessage),
    Data { request: u32, data: Vec<u8> },
}

#[derive(Debug, thiserror::Error)]
pub enum ClipboardError {
    #[error("cannot reach the clipboard: {0}")]
    Clipboard(#[from] rikka_clipboard::Error),
    #[error("cannot follow the clipboard: {0}")]
    Thread(#[from] std::io::Error),
    #[error("the clipboard reader stopped before it began")]
    Exited,
}

impl From<rikka_worker::Error<Infallible>> for ClipboardError {
    fn from(error: rikka_worker::Error<Infallible>) -> ClipboardError {
        match error {
            rikka_worker::Error::Spawn(error) => ClipboardError::Thread(error),
            rikka_worker::Error::Startup(never) => match never {},
            rikka_worker::Error::Exited => ClipboardError::Exited,
        }
    }
}

type Sink = dyn Fn(Outgoing) + Send + Sync;

enum Reading {
    Changed(Change),
    Replaced,
    Requested {
        serial: u32,
        request: u32,
        mime: String,
    },
    Stop,
}

#[derive(Clone)]
pub struct ClipboardSync(Arc<Inner>);

struct Inner {
    clipboard: Arc<Clipboard>,
    peer: Arc<Peer>,
    readings: Arc<CommandSender<Reading>>,
    _reader: Worker<Arc<CommandSender<Reading>>>,
}

impl ClipboardSync {
    pub const SETTLES: bool = Clipboard::KEEPS_CONTENT_AFTER_CLOSE;

    pub fn start(
        outgoing: impl Fn(Outgoing) + Send + Sync + 'static,
    ) -> Result<ClipboardSync, ClipboardError> {
        let outgoing: Arc<Sink> = Arc::new(outgoing);
        let clipboard = Arc::new(Clipboard::connect()?);
        let requests = Arc::clone(&outgoing);
        let peer = Peer::new(move |message| requests(Outgoing::Message(message)));
        let (readings, received) = command_channel(|| Reading::Stop)?;
        let readings = Arc::new(readings);
        let reader = Reader {
            clipboard: Arc::clone(&clipboard),
            outgoing,
            serial: 0,
            deferred: Vec::new(),
        };
        let worker = Worker::spawn(THREAD, Arc::clone(&readings), move || {
            Ok::<_, Infallible>(move || reader.run(&received))
        })?;
        let watching = Arc::clone(&peer);
        let changes = Arc::clone(&readings);
        clipboard.watch(move |change| {
            if change.selection() != Selection::Clipboard || change.is_ours() {
                return;
            }
            watching.left_clipboard();
            if let Err(error) = changes.send(Reading::Changed(change.clone())) {
                tracing::debug!("the clipboard reader stopped: {error}");
            }
        })?;
        Ok(ClipboardSync(Arc::new(Inner {
            clipboard,
            peer,
            readings,
            _reader: worker,
        })))
    }

    pub fn receive(&self, message: ClipboardMessage) {
        match message {
            ClipboardMessage::Offer { serial, entries } => {
                let Some(lazy) = self.0.peer.adopt(serial, entries) else {
                    return;
                };
                self.read(Reading::Replaced);
                if let Err(error) = self.0.clipboard.publish_lazy(Selection::Clipboard, lazy) {
                    tracing::warn!("cannot offer the peer's clipboard: {error}");
                }
            }
            ClipboardMessage::Request {
                serial,
                request,
                mime,
            } => self.read(Reading::Requested {
                serial,
                request,
                mime,
            }),
            ClipboardMessage::Unavailable { request } => self.0.peer.unavailable(request),
        }
    }

    pub fn delivered(&self, request: u32, data: Vec<u8>) {
        self.0.peer.delivered(request, data);
    }

    pub fn settle(&self, patience: Duration) {
        if !Self::SETTLES {
            return;
        }
        let Some(offer) = self.0.peer.settle(patience) else {
            return;
        };
        if let Err(error) = self.0.clipboard.publish(Selection::Clipboard, offer) {
            tracing::warn!("cannot keep the peer's clipboard: {error}");
        }
    }

    fn read(&self, reading: Reading) {
        if let Err(error) = self.0.readings.send(reading) {
            tracing::debug!("the clipboard reader stopped: {error}");
        }
    }
}

impl Drop for Inner {
    fn drop(&mut self) {
        self.peer.close();
        self.clipboard.close();
    }
}

impl std::fmt::Debug for ClipboardSync {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter
            .debug_struct("ClipboardSync")
            .finish_non_exhaustive()
    }
}

struct Reader {
    clipboard: Arc<Clipboard>,
    outgoing: Arc<Sink>,
    serial: u32,
    deferred: Vec<String>,
}

impl Reader {
    fn run(mut self, readings: &CommandReceiver<Reading>) {
        loop {
            for reading in readings.drain() {
                match reading {
                    Reading::Changed(change) => self.changed(&change),
                    Reading::Replaced => self.withdraw(),
                    Reading::Requested {
                        serial,
                        request,
                        mime,
                    } => self.requested(serial, request, &mime),
                    Reading::Stop => return,
                }
            }
            if let Err(error) = readings.wait() {
                tracing::warn!("the clipboard readings stopped: {error}");
                return;
            }
        }
    }

    fn withdraw(&mut self) {
        self.serial = self.serial.wrapping_add(1);
        self.deferred.clear();
    }

    fn changed(&mut self, change: &Change) {
        self.withdraw();
        if self.clipboard.is_secret(change) {
            return;
        }
        let entries = self.entries(change.mime_types());
        if entries.is_empty() {
            return;
        }
        self.deferred = entries
            .iter()
            .filter(|entry| entry.content == ClipboardContent::Deferred)
            .map(|entry| entry.mime.clone())
            .collect();
        (self.outgoing)(Outgoing::Message(ClipboardMessage::Offer {
            serial: self.serial,
            entries,
        }));
    }

    fn entries(&self, offered: &[String]) -> Vec<ClipboardEntry> {
        let mut entries = Vec::new();
        if let Some(mime) = text_mime(offered) {
            let read =
                self.clipboard
                    .read_within(Selection::Clipboard, mime, LONGEST_INLINE_CLIPBOARD);
            match read.map(String::from_utf8) {
                Ok(Ok(text)) => entries.push(ClipboardEntry {
                    mime: CLIPBOARD_TEXT.to_owned(),
                    content: ClipboardContent::Inline(text.into_bytes()),
                }),
                Ok(Err(_)) => tracing::debug!("the clipboard text is not UTF-8"),
                Err(error) => tracing::debug!("the clipboard text is not shared: {error}"),
            }
        }
        if offered.iter().any(|mime| mime == PNG) {
            entries.push(ClipboardEntry {
                mime: CLIPBOARD_PNG.to_owned(),
                content: ClipboardContent::Deferred,
            });
        }
        entries
    }

    fn requested(&self, serial: u32, request: u32, mime: &str) {
        let offered = serial == self.serial && self.deferred.iter().any(|known| known == mime);
        let reply = match offered {
            true => {
                let limit = usize::try_from(LONGEST_CLIPBOARD_DATA).unwrap_or(usize::MAX);
                match self
                    .clipboard
                    .read_within(Selection::Clipboard, mime, limit)
                {
                    Ok(data) => Outgoing::Data { request, data },
                    Err(error) => {
                        tracing::debug!(mime, "cannot read the requested clipboard data: {error}");
                        Outgoing::Message(ClipboardMessage::Unavailable { request })
                    }
                }
            }
            false => Outgoing::Message(ClipboardMessage::Unavailable { request }),
        };
        (self.outgoing)(reply);
    }
}
