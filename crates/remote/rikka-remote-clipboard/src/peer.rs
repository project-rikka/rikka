use std::collections::HashMap;
use std::sync::{Arc, Weak, mpsc};
use std::time::{Duration, Instant};

use rikka_clipboard::{Lazy, Offer, TEXT_TYPES};
use rikka_remote_wire::{
    CLIPBOARD_TEXT, ClipboardContent, ClipboardEntry, ClipboardMessage, LONGEST_INLINE_CLIPBOARD,
};
use rikka_sync::Mutex;

const FETCH_PATIENCE: Duration = Duration::from_secs(60);

type Answer = Option<Arc<[u8]>>;
type Requests = dyn Fn(ClipboardMessage) + Send + Sync;

pub struct Peer {
    state: Mutex<State>,
    requests: Box<Requests>,
}

#[derive(Default)]
struct State {
    offer: Option<Held>,
    fetches: HashMap<u32, Fetch>,
    next_request: u32,
    closed: bool,
}

struct Held {
    serial: u32,
    entries: Vec<Entry>,
    on_clipboard: bool,
}

struct Entry {
    mime: String,
    data: Option<Arc<[u8]>>,
}

struct Fetch {
    serial: u32,
    mime: String,
    waiters: Vec<mpsc::SyncSender<Answer>>,
}

enum Lookup {
    Ready(Answer),
    Waiting {
        answer: mpsc::Receiver<Answer>,
        request: u32,
        asks: bool,
    },
}

impl Peer {
    pub fn new(requests: impl Fn(ClipboardMessage) + Send + Sync + 'static) -> Arc<Peer> {
        Arc::new(Peer {
            state: Mutex::new(State::default()),
            requests: Box::new(requests),
        })
    }

    pub fn adopt(self: &Arc<Self>, serial: u32, entries: Vec<ClipboardEntry>) -> Option<Lazy> {
        let entries: Vec<Entry> = entries.into_iter().filter_map(accept).collect();
        let mut state = self.state.lock();
        if state.closed || entries.is_empty() {
            return None;
        }
        state.fetches.clear();
        let mime_types = local_mime_types(&entries);
        state.offer = Some(Held {
            serial,
            entries,
            on_clipboard: true,
        });
        drop(state);
        let peer: Weak<Peer> = Arc::downgrade(self);
        Some(Lazy::new(mime_types, move |mime| {
            peer.upgrade()?
                .fetch(serial, wire_mime(mime), Instant::now() + FETCH_PATIENCE)
        }))
    }

    pub fn delivered(&self, request: u32, data: Vec<u8>) {
        let data: Arc<[u8]> = Arc::from(data);
        let mut state = self.state.lock();
        let Some(fetch) = state.fetches.remove(&request) else {
            return;
        };
        if let Some(entry) = state.entry_mut(fetch.serial, &fetch.mime) {
            entry.data = Some(Arc::clone(&data));
        }
        drop(state);
        for waiter in fetch.waiters {
            if waiter.try_send(Some(Arc::clone(&data))).is_err() {
                tracing::trace!(request, "a clipboard reader stopped waiting");
            }
        }
    }

    pub fn unavailable(&self, request: u32) {
        let fetch = self.state.lock().fetches.remove(&request);
        if fetch.is_some() {
            tracing::debug!(request, "the peer could not supply clipboard data");
        }
    }

    pub fn left_clipboard(&self) {
        if let Some(held) = &mut self.state.lock().offer {
            held.on_clipboard = false;
        }
    }

    pub fn close(&self) {
        let mut state = self.state.lock();
        state.closed = true;
        state.fetches.clear();
    }

    pub fn settle(&self, patience: Duration) -> Option<Offer> {
        let deadline = Instant::now() + patience;
        let (serial, pending) = {
            let state = self.state.lock();
            let held = state.offer.as_ref().filter(|held| held.on_clipboard)?;
            let pending: Vec<String> = held
                .entries
                .iter()
                .filter(|entry| entry.data.is_none())
                .map(|entry| entry.mime.clone())
                .collect();
            (held.serial, pending)
        };
        if pending.is_empty() {
            return None;
        }
        for mime in &pending {
            self.fetch(serial, mime, deadline)?;
        }
        let state = self.state.lock();
        let held = state
            .offer
            .as_ref()
            .filter(|held| held.on_clipboard && held.serial == serial)?;
        held.entries.iter().try_fold(Offer::new(), |offer, entry| {
            let data = entry.data.clone()?;
            Some(match entry.mime == CLIPBOARD_TEXT {
                true => offer.with_text(String::from_utf8_lossy(&data)),
                false => offer.with(entry.mime.clone(), data),
            })
        })
    }

    fn fetch(&self, serial: u32, mime: &str, deadline: Instant) -> Answer {
        let (answer, request, asks) = match self.lookup(serial, mime) {
            Lookup::Ready(data) => return data,
            Lookup::Waiting {
                answer,
                request,
                asks,
            } => (answer, request, asks),
        };
        if asks {
            (self.requests)(ClipboardMessage::Request {
                serial,
                request,
                mime: mime.to_owned(),
            });
        }
        let patience = deadline.saturating_duration_since(Instant::now());
        match answer.recv_timeout(patience) {
            Ok(data) => data,
            Err(mpsc::RecvTimeoutError::Timeout) => {
                tracing::debug!(mime, "the peer's clipboard data did not arrive in time");
                self.state.lock().fetches.remove(&request);
                None
            }
            Err(mpsc::RecvTimeoutError::Disconnected) => None,
        }
    }

    fn lookup(&self, serial: u32, mime: &str) -> Lookup {
        let mut state = self.state.lock();
        let Some(entry) = state.entry_mut(serial, mime) else {
            return Lookup::Ready(None);
        };
        if let Some(data) = &entry.data {
            return Lookup::Ready(Some(Arc::clone(data)));
        }
        if state.closed {
            return Lookup::Ready(None);
        }
        let (waiter, answer) = mpsc::sync_channel(1);
        let joined = state
            .fetches
            .iter_mut()
            .find(|(_, fetch)| fetch.serial == serial && fetch.mime == mime);
        if let Some((&request, fetch)) = joined {
            fetch.waiters.push(waiter);
            return Lookup::Waiting {
                answer,
                request,
                asks: false,
            };
        }
        let request = state.next_request;
        state.next_request = request.wrapping_add(1);
        state.fetches.insert(
            request,
            Fetch {
                serial,
                mime: mime.to_owned(),
                waiters: vec![waiter],
            },
        );
        Lookup::Waiting {
            answer,
            request,
            asks: true,
        }
    }
}

impl State {
    fn entry_mut(&mut self, serial: u32, mime: &str) -> Option<&mut Entry> {
        self.offer
            .as_mut()
            .filter(|held| held.serial == serial)?
            .entries
            .iter_mut()
            .find(|entry| entry.mime == mime)
    }
}

impl std::fmt::Debug for Peer {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.debug_struct("Peer").finish_non_exhaustive()
    }
}

fn accept(entry: ClipboardEntry) -> Option<Entry> {
    let ClipboardEntry { mime, content } = entry;
    if !mime.contains('/') {
        return None;
    }
    let data = match content {
        ClipboardContent::Inline(data) if data.len() <= LONGEST_INLINE_CLIPBOARD => data,
        ClipboardContent::Inline(_) => return None,
        ClipboardContent::Deferred if mime == CLIPBOARD_TEXT => return None,
        ClipboardContent::Deferred => {
            return Some(Entry { mime, data: None });
        }
    };
    if mime == CLIPBOARD_TEXT && std::str::from_utf8(&data).is_err() {
        return None;
    }
    Some(Entry {
        mime,
        data: Some(Arc::from(data)),
    })
}

fn local_mime_types(entries: &[Entry]) -> Vec<String> {
    let mut mime_types: Vec<String> = Vec::new();
    for entry in entries {
        let local = match entry.mime == CLIPBOARD_TEXT {
            true => TEXT_TYPES.to_vec(),
            false => vec![entry.mime.as_str()],
        };
        for mime in local {
            if !mime_types.iter().any(|known| known == mime) {
                mime_types.push(mime.to_owned());
            }
        }
    }
    mime_types
}

fn wire_mime(local: &str) -> &str {
    match TEXT_TYPES.contains(&local) {
        true => CLIPBOARD_TEXT,
        false => local,
    }
}
