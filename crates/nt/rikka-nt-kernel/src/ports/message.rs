use std::collections::HashMap;
use std::sync::Arc;
use std::sync::atomic::{AtomicU32, Ordering};

use rikka_nt_abi::{ClientId, NtStatus};
use rikka_nt_shared::Mutex;

use super::wait::Receiver;
use super::{Attachments, Parcel, Port, Sender};
use crate::objects::Object;
use crate::process::Process;

pub(crate) const HEADER_LEN: usize = 0x28;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u16)]
pub(crate) enum Kind {
    Request = 1,
    Reply = 2,
    Datagram = 3,
    PortClosed = 5,
    ConnectionRequest = 10,
    ConnectionReply = 11,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Side {
    Origin,
    Answerer,
}

impl Side {
    pub(crate) fn other(self) -> Self {
        match self {
            Self::Origin => Self::Answerer,
            Self::Answerer => Self::Origin,
        }
    }
}

#[derive(Debug)]
struct State {
    data: Arc<Vec<u8>>,
    data_offset: u16,
    attachments: Attachments,
    sender: Sender,
    writer: ClientId,
    contexts: [u64; 2],
    waiting: [Option<Arc<Receiver>>; 2],
    is_canceled: bool,
}

#[derive(Debug)]
pub(crate) struct Message {
    pub(crate) id: u32,
    origin: Arc<Port>,
    answerer: Arc<Port>,
    state: Mutex<State>,
}

impl Message {
    fn new(
        id: u32,
        origin: Arc<Port>,
        answerer: Arc<Port>,
        sender: Sender,
        parcel: Parcel,
    ) -> Arc<Self> {
        Arc::new(Self {
            id,
            origin,
            answerer,
            state: Mutex::new(State {
                data: Arc::new(parcel.data),
                data_offset: parcel.data_offset,
                attachments: parcel.attachments,
                writer: sender.client,
                sender,
                contexts: [parcel.context.unwrap_or_default(), 0],
                waiting: [None, None],
                is_canceled: false,
            }),
        })
    }

    pub(crate) fn origin(&self) -> &Arc<Port> {
        &self.origin
    }

    pub(crate) fn answerer(&self) -> &Arc<Port> {
        &self.answerer
    }

    pub(super) fn side_of(&self, port: &Port) -> Side {
        if std::ptr::eq(&raw const *self.origin, port) || std::ptr::eq(self.origin.queue(), port) {
            Side::Origin
        } else {
            Side::Answerer
        }
    }

    pub(crate) fn total_len(&self) -> usize {
        self.state.lock().data.len() + HEADER_LEN
    }

    pub(crate) fn data(&self) -> Arc<Vec<u8>> {
        self.state.lock().data.clone()
    }

    pub(crate) fn data_offset(&self) -> u16 {
        self.state.lock().data_offset
    }

    pub(crate) fn writer(&self) -> ClientId {
        self.state.lock().writer
    }

    pub(crate) fn is_of_kernel(&self) -> bool {
        self.state.lock().sender.is_kernel
    }

    pub(crate) fn sender_token(&self) -> Arc<Object> {
        self.state.lock().sender.token.clone()
    }

    pub(crate) fn context(&self, side: Side) -> u64 {
        self.state.lock().contexts[side as usize]
    }

    pub(crate) fn with_attachments<T>(&self, with: impl FnOnce(&mut Attachments) -> T) -> T {
        with(&mut self.state.lock().attachments)
    }

    pub(super) fn refill(&self, side: Side, parcel: Parcel) {
        let writer = Process::current().threads.current();
        let mut state = self.state.lock();
        if let Ok(writer) = writer {
            state.writer = writer.client;
        }
        state.data = Arc::new(parcel.data);
        state.data_offset = parcel.data_offset;
        state.attachments = parcel.attachments;
        if let Some(context) = parcel.context {
            state.contexts[side as usize] = context;
        }
    }

    pub(super) fn expect_answer(&self, side: Side, receiver: Arc<Receiver>) {
        self.state.lock().waiting[side as usize] = Some(receiver);
    }

    pub(super) fn stop_expecting(&self, side: Side) {
        self.state.lock().waiting[side as usize] = None;
    }

    pub(super) fn is_canceled(&self) -> bool {
        self.state.lock().is_canceled
    }

    pub(crate) fn cancel(&self) {
        self.state.lock().is_canceled = true;
    }

    pub(super) fn pass_on(self: &Arc<Self>, to: Side, kind: Kind, is_open: bool) {
        let port = match to {
            Side::Origin => &self.origin,
            Side::Answerer => &self.answerer,
        };
        let waiting = self.state.lock().waiting[to as usize].take();
        if let Some(receiver) = waiting {
            let delivery = super::Delivery {
                message: self.clone(),
                kind,
                is_open,
                port: port.clone(),
                sequence: port.sequence.fetch_add(1, Ordering::AcqRel) + 1,
            };
            if receiver.give(delivery).is_ok() {
                return;
            }
        }
        port.deliver(self.clone(), kind, is_open);
    }

    pub(super) fn end(&self, reason: NtStatus) {
        let mut state = self.state.lock();
        state.is_canceled = true;
        let waiting = std::mem::take(&mut state.waiting);
        drop(state);
        for receiver in waiting.into_iter().flatten() {
            receiver.end(reason);
        }
    }
}

#[derive(Debug, Default)]
pub(crate) struct Messages {
    open: Mutex<HashMap<u32, Arc<Message>>>,
    last: AtomicU32,
}

impl Messages {
    fn next_id(&self) -> u32 {
        const ID_MASK: u32 = 0x7fff_ffff;
        loop {
            let id = (self.last.fetch_add(1, Ordering::Relaxed) + 1) & ID_MASK;
            if id != 0 {
                return id;
            }
        }
    }

    pub(super) fn unanswered(
        &self,
        origin: Arc<Port>,
        answerer: Arc<Port>,
        sender: Sender,
        parcel: Parcel,
    ) -> Arc<Message> {
        Message::new(self.next_id(), origin, answerer, sender, parcel)
    }

    pub(super) fn add(
        &self,
        origin: Arc<Port>,
        answerer: Arc<Port>,
        sender: Sender,
        parcel: Parcel,
    ) -> Arc<Message> {
        let mut open = self.open.lock();
        let id = loop {
            let id = self.next_id();
            if !open.contains_key(&id) {
                break id;
            }
        };
        let message = Message::new(id, origin, answerer, sender, parcel);
        open.insert(id, message.clone());
        message
    }

    pub(crate) fn get(&self, id: u32) -> Option<Arc<Message>> {
        self.open.lock().get(&id).cloned()
    }

    pub(super) fn remove(&self, message: &Message) {
        self.open.lock().remove(&message.id);
    }

    pub(super) fn end_between(&self, port: &Arc<Port>, reason: NtStatus) {
        let ended: Vec<_> = self
            .open
            .lock()
            .extract_if(|_, message| {
                Arc::ptr_eq(&message.origin, port) || Arc::ptr_eq(&message.answerer, port)
            })
            .collect();
        for (_, message) in ended {
            message.end(reason);
        }
    }
}
