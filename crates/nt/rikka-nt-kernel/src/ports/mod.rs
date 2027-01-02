mod attachments;
mod handshake;
mod message;
mod sections;
mod wait;

use std::collections::VecDeque;
use std::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, Ordering};
use std::sync::{Arc, Weak};

use rikka_nt_abi::{ClientId, NtStatus};
use rikka_nt_shared::{Mutex, OnceLock};

pub(crate) use attachments::{Attached, Attachments};
use handshake::Handshake;
pub(crate) use handshake::{Mapped, SharedView};
pub(crate) use message::{HEADER_LEN, Kind, Message, Messages, Side};
pub(crate) use sections::{PortSection, Region, Views};
use wait::Receiver;

use crate::objects::{Deadline, Event, IoCompletion, Object, Packet, Waitable};
use crate::process::Process;
use crate::security::Token;
use crate::session::Session;

pub(crate) mod port_flag {
    pub(crate) const IS_CLASSIC: u32 = 0x1000;
    pub(crate) const IS_WAITED_FOR: u32 = 0x4_0000;
}

#[derive(Clone, Copy, Debug)]
pub(crate) struct Limits {
    pub(crate) flags: u32,
    pub(crate) message_len: usize,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Role {
    Listener,
    Server,
    Client,
}

#[derive(Clone, Debug)]
pub(crate) struct Delivery {
    pub(crate) message: Arc<Message>,
    pub(crate) kind: Kind,
    pub(crate) is_open: bool,
    pub(crate) port: Arc<Port>,
    pub(crate) sequence: u32,
}

#[derive(Debug, Default)]
struct Inbox {
    deliveries: VecDeque<Delivery>,
    receivers: Vec<Arc<Receiver>>,
}

#[derive(Debug)]
struct Link {
    listener: Arc<Port>,
    peer: OnceLock<Weak<Port>>,
}

#[derive(Clone, Copy, Debug)]
pub(crate) struct Keeper {
    pub(crate) connected: fn(),
    pub(crate) answer: fn(&[u8]) -> Vec<u8>,
}

#[derive(Debug)]
pub(crate) struct Port {
    role: Role,
    flags: AtomicU32,
    message_len: usize,
    context: AtomicU64,
    process: Option<Arc<Process>>,
    inbox: Mutex<Inbox>,
    link: Option<Link>,
    handles: AtomicU32,
    has_ended: AtomicBool,
    is_disconnected: AtomicBool,
    sequence: AtomicU32,
    completion: OnceLock<(Arc<Object>, u64)>,
    keeper: Option<Keeper>,
    kept: Mutex<Vec<Arc<Port>>>,
    signal: OnceLock<Event>,
    handshake: Mutex<Handshake>,
    pub(crate) sections: Mutex<Vec<Arc<PortSection>>>,
}

#[derive(Debug, Default)]
pub(crate) struct Parcel {
    pub(crate) data: Vec<u8>,
    pub(crate) data_offset: u16,
    pub(crate) attachments: Attachments,
    pub(crate) context: Option<u64>,
}

#[derive(Debug)]
pub(crate) struct Sent {
    pub(crate) message: Arc<Message>,
    side: Side,
    answer: Option<Arc<Receiver>>,
}

impl Sent {
    fn new(message: &Arc<Message>, side: Side, waits: bool) -> Self {
        let answer = waits.then(Arc::<Receiver>::default);
        if let Some(answer) = &answer {
            message.expect_answer(side, answer.clone());
        }
        Self {
            message: message.clone(),
            side,
            answer,
        }
    }

    pub(crate) fn wait(&self, deadline: Deadline) -> Result<Delivery, NtStatus> {
        let receiver = self.answer.as_ref().ok_or(NtStatus::UNSUCCESSFUL)?;
        let received = receiver.wait(deadline).or_else(|| {
            self.message.stop_expecting(self.side);
            receiver.take()
        });
        match received {
            Some(delivery) => Ok(delivery),
            None if receiver.is_ended() => Err(receiver.reason()),
            None => {
                self.message.cancel();
                Err(NtStatus::TIMEOUT)
            }
        }
    }
}

#[derive(Clone, Debug)]
pub(crate) struct Sender {
    pub(crate) client: ClientId,
    pub(crate) token: Arc<Object>,
    pub(crate) is_kernel: bool,
}

#[derive(Clone, Copy, Debug)]
pub(crate) struct Manner {
    pub(crate) releases: bool,
    pub(crate) is_synchronous: bool,
}

impl Port {
    fn new(role: Role, limits: Limits, context: u64, link: Option<Link>) -> Self {
        Self {
            role,
            flags: AtomicU32::new(limits.flags),
            message_len: limits.message_len,
            context: AtomicU64::new(context),
            process: Process::known_shared(),
            inbox: Mutex::default(),
            link,
            handles: AtomicU32::new(0),
            has_ended: AtomicBool::new(false),
            is_disconnected: AtomicBool::new(false),
            sequence: AtomicU32::new(0),
            completion: OnceLock::new(),
            keeper: None,
            kept: Mutex::default(),
            signal: OnceLock::new(),
            handshake: Mutex::default(),
            sections: Mutex::default(),
        }
    }

    pub(crate) fn listen(limits: Limits) -> Arc<Self> {
        Arc::new(Self::new(Role::Listener, limits, 0, None))
    }

    pub(crate) fn kept_by(keeper: Keeper) -> Arc<Self> {
        let limits = Limits {
            flags: 0,
            message_len: usize::from(u16::MAX),
        };
        Arc::new(Self {
            keeper: Some(keeper),
            ..Self::new(Role::Listener, limits, 0, None)
        })
    }

    fn attend(self: &Arc<Self>, keeper: Keeper, message: &Arc<Message>, kind: Kind) {
        let parcel = |data| Parcel {
            data,
            ..Parcel::default()
        };
        match kind {
            Kind::ConnectionRequest => {
                let limits = Limits {
                    flags: self.flags(),
                    message_len: self.message_len,
                };
                match self.make_server(message, limits, 0) {
                    Ok(end) => {
                        self.kept.lock().push(end);
                        Self::confirm(message, Parcel::default());
                        (keeper.connected)();
                    }
                    Err(_) => Self::refuse(message),
                }
            }
            Kind::Request => {
                let answer = (keeper.answer)(&message.data());
                Session::current().messages.remove(message);
                message.refill(Side::Answerer, parcel(answer));
                message.pass_on(Side::Origin, Kind::Reply, false);
            }
            Kind::PortClosed => self
                .kept
                .lock()
                .retain(|end| !end.is_disconnected.load(Ordering::Acquire)),
            _ => {}
        }
    }

    pub(crate) fn client_of(listener: &Arc<Self>, limits: Limits) -> Arc<Self> {
        let link = Link {
            listener: listener.clone(),
            peer: OnceLock::new(),
        };
        Arc::new(Self::new(Role::Client, limits, 0, Some(link)))
    }

    pub(crate) fn role(&self) -> Role {
        self.role
    }

    pub(crate) fn maker(&self) -> (u32, Arc<Object>) {
        match &self.process {
            Some(process) => (process.id(), process.token()),
            None => (0, Arc::new(Object::Token(Token::system()))),
        }
    }

    pub(crate) fn flags(&self) -> u32 {
        self.flags.load(Ordering::Relaxed)
    }

    pub(crate) fn set_flags(&self, flags: u32) {
        self.flags.store(flags, Ordering::Relaxed);
    }

    pub(crate) fn is_waited_for(&self) -> bool {
        self.flags() & port_flag::IS_WAITED_FOR != 0
    }

    pub(crate) fn is_classic(&self) -> bool {
        self.flags() & port_flag::IS_CLASSIC != 0
    }

    pub(crate) fn message_len(&self) -> usize {
        self.message_len
    }

    pub(crate) fn context(&self) -> u64 {
        self.context.load(Ordering::Relaxed)
    }

    pub(crate) fn set_context(&self, context: u64) {
        self.context.store(context, Ordering::Relaxed);
    }

    pub(crate) fn sequence(&self) -> u32 {
        self.sequence.load(Ordering::Acquire)
    }

    pub(crate) fn peer(&self) -> Result<Arc<Self>, NtStatus> {
        if self.is_disconnected.load(Ordering::Acquire) {
            return Err(NtStatus::PORT_DISCONNECTED);
        }
        self.link
            .as_ref()
            .and_then(|link| link.peer.get()?.upgrade())
            .ok_or(NtStatus::PORT_DISCONNECTED)
    }

    fn queue(&self) -> &Self {
        match (&self.link, self.role) {
            (Some(link), Role::Server) => &link.listener,
            _ => self,
        }
    }

    pub(crate) fn report_to(&self, port: Arc<Object>, key: u64) -> Result<(), NtStatus> {
        port.expect::<IoCompletion>()?;
        self.completion
            .set((port, key))
            .map_err(|_| NtStatus::INVALID_PARAMETER)?;
        let waiting = self.inbox.lock().deliveries.len();
        for _ in 0..waiting {
            self.report();
        }
        Ok(())
    }

    fn report(&self) {
        let Some((port, key)) = self.completion.get() else {
            return;
        };
        let packet = Packet {
            key: *key,
            ..Packet::default()
        };
        let posted = port
            .expect::<IoCompletion>()
            .and_then(|port| port.post(packet));
        if let Err(status) = posted {
            tracing::warn!(%status, "failed to report message");
        }
    }

    pub(crate) fn waitable(&self) -> Result<Waitable<'_>, NtStatus> {
        let queue = self.queue();
        if let Some(signal) = queue.signal.get() {
            return Ok(signal.waitable());
        }
        let inbox = queue.inbox.lock();
        let made = Event::new(true, !inbox.deliveries.is_empty());
        let signal = queue.signal.get_or_init(|| made);
        drop(inbox);
        Ok(signal.waitable())
    }

    fn deliver(self: &Arc<Self>, message: Arc<Message>, kind: Kind, is_open: bool) {
        let delivery = Delivery {
            message,
            kind,
            is_open,
            port: self.clone(),
            sequence: self.sequence.fetch_add(1, Ordering::AcqRel) + 1,
        };
        if let Some(link) = &self.link
            && self.role == Role::Server
            && let Some(keeper) = link.listener.keeper
        {
            return link
                .listener
                .attend(keeper, &delivery.message, delivery.kind);
        }
        if let Some(keeper) = self.keeper {
            return self.attend(keeper, &delivery.message, delivery.kind);
        }
        let queue = self.queue();
        let mut inbox = queue.inbox.lock();
        let mut delivery = delivery;
        while let Some(receiver) = inbox.receivers.pop() {
            match receiver.give(delivery) {
                Ok(()) => return,
                Err(refused) => delivery = refused,
            }
        }
        inbox.deliveries.push_back(delivery);
        if let Some(signal) = queue.signal.get() {
            let _ = signal.set();
        }
        drop(inbox);
        queue.report();
    }

    pub(crate) fn receive(
        &self,
        limit: usize,
        deadline: Deadline,
    ) -> Result<Option<Delivery>, Oversized> {
        let queue = self.queue();
        let mut inbox = queue.inbox.lock();
        if let Some(first) = inbox.deliveries.front() {
            let len = first.message.total_len();
            if len > limit {
                return Err(Oversized(len));
            }
            let taken = inbox.deliveries.pop_front();
            if inbox.deliveries.is_empty()
                && let Some(signal) = queue.signal.get()
            {
                let _ = signal.reset();
            }
            return Ok(taken);
        }
        if deadline == Deadline::PAST {
            return Ok(None);
        }
        let receiver = Arc::new(Receiver::default());
        inbox.receivers.push(receiver.clone());
        drop(inbox);
        let received = receiver.wait(deadline);
        if received.is_none() {
            let mut inbox = queue.inbox.lock();
            inbox
                .receivers
                .retain(|waiting| !Arc::ptr_eq(waiting, &receiver));
            drop(inbox);
            return Ok(receiver.take());
        }
        if let Some(delivery) = &received
            && delivery.message.total_len() > limit
        {
            let len = delivery.message.total_len();
            let mut inbox = queue.inbox.lock();
            inbox.deliveries.extend(received);
            inbox.deliveries.rotate_right(1);
            return Err(Oversized(len));
        }
        Ok(received)
    }

    pub(crate) fn ask(self: &Arc<Self>, sender: Sender, parcel: Parcel, waits: bool) -> Sent {
        let link = self.link.as_ref().expect("a client has a listener");
        let message =
            Session::current()
                .messages
                .add(self.clone(), link.listener.clone(), sender, parcel);
        let sent = Sent::new(&message, Side::Origin, waits);
        link.listener
            .deliver(message, Kind::ConnectionRequest, true);
        sent
    }

    pub(crate) fn make_server(
        self: &Arc<Self>,
        request: &Arc<Message>,
        limits: Limits,
        context: u64,
    ) -> Result<Arc<Self>, NtStatus> {
        let client = request.origin();
        let client_link = client.link.as_ref().ok_or(NtStatus::INVALID_PARAMETER)?;
        let peer = OnceLock::new();
        let _ = peer.set(Arc::downgrade(client));
        let server = Self::new(
            Role::Server,
            limits,
            context,
            Some(Link {
                listener: self.clone(),
                peer,
            }),
        );
        let server = Arc::new(server);
        client_link
            .peer
            .set(Arc::downgrade(&server))
            .map_err(|_| NtStatus::INVALID_PARAMETER)?;
        Ok(server)
    }

    pub(crate) fn refuse(request: &Arc<Message>) {
        Session::current().messages.remove(request);
        request.end(NtStatus::PORT_CONNECTION_REFUSED);
    }

    pub(crate) fn confirm(request: &Arc<Message>, parcel: Parcel) {
        Session::current().messages.remove(request);
        request.refill(Side::Answerer, parcel);
        request.pass_on(Side::Origin, Kind::ConnectionReply, false);
    }

    pub(crate) fn send(
        self: &Arc<Self>,
        sender: Sender,
        manner: Manner,
        parcel: Parcel,
    ) -> Result<Sent, NtStatus> {
        let peer = match self.role {
            Role::Listener => self.clone(),
            _ => self.peer()?,
        };
        if parcel.data.len() + message::HEADER_LEN > self.message_len {
            return Err(NtStatus::PORT_MESSAGE_TOO_LONG);
        }
        let expects_answer = manner.is_synchronous || !manner.releases;
        let messages = &Session::current().messages;
        let message = if expects_answer {
            messages.add(self.clone(), peer.clone(), sender, parcel)
        } else {
            messages.unanswered(self.clone(), peer.clone(), sender, parcel)
        };
        let sent = Sent::new(&message, Side::Origin, manner.is_synchronous);
        let kind = if expects_answer {
            Kind::Request
        } else {
            Kind::Datagram
        };
        peer.deliver(message, kind, expects_answer);
        Ok(sent)
    }

    pub(crate) fn reply(
        &self,
        message: &Arc<Message>,
        manner: Manner,
        parcel: Parcel,
    ) -> Result<Sent, NtStatus> {
        let kind = if manner.is_synchronous {
            Kind::Request
        } else {
            Kind::Reply
        };
        self.pass(message, manner, kind, parcel)
    }

    pub(crate) fn pass(
        &self,
        message: &Arc<Message>,
        manner: Manner,
        kind: Kind,
        parcel: Parcel,
    ) -> Result<Sent, NtStatus> {
        let side = message.side_of(self);
        if manner.releases {
            Session::current().messages.remove(message);
        }
        if message.is_canceled() {
            return Err(NtStatus::REQUEST_CANCELED);
        }
        message.refill(side, parcel);
        let sent = Sent::new(message, side, manner.is_synchronous);
        message.pass_on(side.other(), kind, !manner.releases);
        Ok(sent)
    }

    pub(crate) fn disconnect(self: &Arc<Self>) {
        let peer = self.peer();
        if self.is_disconnected.swap(true, Ordering::AcqRel) {
            return;
        }
        match self.role {
            Role::Listener => {
                let waiting = std::mem::take(&mut self.inbox.lock().deliveries);
                for delivery in waiting {
                    if delivery.kind == Kind::ConnectionRequest {
                        Self::refuse(&delivery.message);
                    }
                }
            }
            Role::Server | Role::Client => {
                if let Ok(peer) = &peer {
                    peer.lose_peer();
                }
                Session::current()
                    .messages
                    .end_between(self, NtStatus::PORT_DISCONNECTED);
            }
        }
    }

    fn farewell_sender(&self) -> Sender {
        let (process, token) = self.maker();
        Sender {
            client: ClientId {
                process: process.into(),
                thread: 0,
            },
            token,
            is_kernel: false,
        }
    }

    fn lose_peer(self: &Arc<Self>) {
        if self.is_disconnected.swap(true, Ordering::AcqRel) {
            return;
        }
        let farewell = Session::current().messages.unanswered(
            self.clone(),
            self.clone(),
            self.farewell_sender(),
            Parcel::default(),
        );
        self.deliver(farewell, Kind::PortClosed, false);
    }

    pub(crate) fn add_handle(&self) {
        self.handles.fetch_add(1, Ordering::AcqRel);
    }

    pub(crate) fn has_ended(&self) -> bool {
        self.has_ended.load(Ordering::Acquire)
    }

    pub(crate) fn remove_handle(self: &Arc<Self>) {
        if self.handles.fetch_sub(1, Ordering::AcqRel) != 1 {
            return;
        }
        self.has_ended.store(true, Ordering::Release);
        self.abandon_handshake();
        self.disconnect();
        let mut inbox = self.queue().inbox.lock();
        let (dropped, kept): (Vec<_>, _) = std::mem::take(&mut inbox.deliveries)
            .into_iter()
            .partition(|delivery| Arc::ptr_eq(&delivery.port, self));
        inbox.deliveries = kept.into();
        drop(inbox);
        drop(dropped);
    }
}

#[derive(Clone, Copy, Debug)]
pub(crate) struct Oversized(pub(crate) usize);
