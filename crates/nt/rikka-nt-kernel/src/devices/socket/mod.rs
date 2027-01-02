mod address;
mod files;
mod locals;
mod options;
mod reactor;
mod unix;
mod way;

use crate::bytes::array;
use std::collections::{HashMap, VecDeque};
use std::os::fd::{AsRawFd, FromRawFd, OwnedFd, RawFd};
use std::sync::atomic::{AtomicU32, AtomicU64, Ordering};
use std::sync::{Arc, Weak};
use std::time::{Duration, Instant};

use rikka_nt_abi::{Handle, NtStatus};
use rikka_nt_shared::{Descriptor, Mutex};

use super::{Control, Device, Opening, network};
use crate::cpu::User;
use crate::io::{Progress, Request};
use crate::narrow::Width;
use crate::objects::{Event, Object};
use crate::process::Process;
use address::{Address, LEN_LIMIT, family_from};
use way::Way;

const FILE_DEVICE_NAMED_PIPE: u32 = 0x11;
const LONGEST_CONNECTING: Duration = Duration::from_secs(21);
const BETWEEN_TRIES: Duration = Duration::from_millis(500);
const TRIES_AGAIN: u32 = 4;
const OVERLAPPED: u32 = 2;

mod code {
    pub(super) const BIND: u32 = 0x1_2003;
    pub(super) const CONNECT: u32 = 0x1_2007;
    pub(super) const START_LISTEN: u32 = 0x1_200b;
    pub(super) const WAIT_FOR_LISTEN: u32 = 0x1_200c;
    pub(super) const ACCEPT: u32 = 0x1_2010;
    pub(super) const RECEIVE: u32 = 0x1_2017;
    pub(super) const RECEIVE_DATAGRAM: u32 = 0x1_201b;
    pub(super) const SEND: u32 = 0x1_201f;
    pub(super) const SEND_DATAGRAM: u32 = 0x1_2023;
    pub(super) const POLL: u32 = 0x1_2024;
    pub(super) const DISCONNECT: u32 = 0x1_202b;
    pub(super) const GET_ADDRESS: u32 = 0x1_202f;
    pub(super) const QUERY_RECEIVE: u32 = 0x1_2033;
    pub(super) const QUERY_HANDLES: u32 = 0x1_2037;
    pub(super) const SET_INFORMATION: u32 = 0x1_203b;
    pub(super) const GET_REMOTE_ADDRESS: u32 = 0x1_203f;
    pub(super) const GET_CONTEXT: u32 = 0x1_2043;
    pub(super) const SET_CONTEXT: u32 = 0x1_2047;
    pub(super) const GET_INFORMATION: u32 = 0x1_207b;
    pub(super) const TRANSMIT_FILE: u32 = 0x1_207f;
    pub(super) const SUPER_ACCEPT: u32 = 0x1_2083;
    pub(super) const EVENT_SELECT: u32 = 0x1_2087;
    pub(super) const ENUM_EVENTS: u32 = 0x1_208b;
    pub(super) const WAIT_FOR_LISTEN_LIFO: u32 = 0x1_2090;
    pub(super) const NO_OPERATION: u32 = 0x1_209f;
    pub(super) const QUERY_ROUTE: u32 = 0x1_20ab;
    pub(super) const AWAIT_ROUTE_CHANGE: u32 = 0x1_20ac;
    pub(super) const LIST_ADDRESSES: u32 = 0x1_20b3;
    pub(super) const AWAIT_ADDRESS_CHANGE: u32 = 0x1_20b4;
    pub(super) const OPTION: u32 = 0x1_20bf;
    pub(super) const SUPER_CONNECT: u32 = 0x1_20c7;
    pub(super) const SUPER_DISCONNECT: u32 = 0x1_20cb;
    pub(super) const RECEIVE_MESSAGE: u32 = 0x1_20cf;
    pub(super) const SEND_MESSAGE: u32 = 0x1_20d3;
}

mod event {
    pub(super) const RECEIVE: u32 = 0x1;
    pub(super) const URGENT: u32 = 0x2;
    pub(super) const SEND: u32 = 0x4;
    pub(super) const DISCONNECT: u32 = 0x8;
    pub(super) const ABORT: u32 = 0x10;
    pub(super) const LOCAL_CLOSE: u32 = 0x20;
    pub(super) const CONNECT: u32 = 0x40;
    pub(super) const ACCEPT: u32 = 0x80;
    pub(super) const CONNECT_FAIL: u32 = 0x100;
    pub(super) const COUNT: usize = 13;
}

pub(super) fn failed() -> NtStatus {
    status_of(
        std::io::Error::last_os_error()
            .raw_os_error()
            .unwrap_or_default(),
    )
}

fn status_of(error: i32) -> NtStatus {
    match error {
        0 => NtStatus::SUCCESS,
        libc::EAGAIN => NtStatus(0xc000_00a3),
        libc::ECONNREFUSED => NtStatus(0xc000_0236),
        libc::ECONNRESET => NtStatus(0xc000_020d),
        libc::ECONNABORTED => NtStatus(0xc000_0241),
        libc::EPIPE => NtStatus(0xc000_013b),
        libc::ETIMEDOUT => NtStatus::IO_TIMEOUT,
        libc::EHOSTUNREACH => NtStatus(0xc000_023d),
        libc::ENETUNREACH => NtStatus(0xc000_023c),
        libc::ENETDOWN => NtStatus(0xc000_009f),
        libc::EADDRINUSE => NtStatus::SHARING_VIOLATION,
        libc::EADDRNOTAVAIL => NtStatus(0xc000_0141),
        libc::EACCES | libc::EPERM => NtStatus::ACCESS_DENIED,
        libc::ENOTCONN => NtStatus(0xc000_0140),
        libc::EISCONN => NtStatus(0xc000_023b),
        libc::EMSGSIZE => NtStatus(0xc000_0206),
        libc::ENOBUFS | libc::ENOMEM => NtStatus::INSUFFICIENT_RESOURCES,
        libc::EFAULT => NtStatus::ACCESS_VIOLATION,
        libc::EOPNOTSUPP | libc::EPROTONOSUPPORT | libc::EAFNOSUPPORT => NtStatus::NOT_SUPPORTED,
        _ => NtStatus::INVALID_PARAMETER,
    }
}

fn made(file: RawFd) -> Result<OwnedFd, NtStatus> {
    if file < 0 {
        Err(failed())
    } else {
        Ok(unsafe { OwnedFd::from_raw_fd(file) })
    }
}

const WOULD_BLOCK: NtStatus = NtStatus(0xc000_00a3);

struct Reader<'a> {
    bytes: &'a [u8],
    width: Width,
}

struct FieldReader<'a> {
    reader: &'a Reader<'a>,
    at: usize,
}

impl FieldReader<'_> {
    fn step(&mut self, len: usize) -> usize {
        let at = self.at.next_multiple_of(len);
        self.at = at + len;
        at
    }

    fn half(&mut self) -> Result<u32, NtStatus> {
        let at = self.step(size_of::<u32>());
        self.reader.half(at)
    }

    fn long(&mut self) -> Result<u64, NtStatus> {
        let at = self.step(size_of::<u64>());
        self.reader.word(at)
    }

    fn pointer(&mut self) -> Result<u64, NtStatus> {
        match self.reader.width {
            Width::Narrow => self.half().map(u64::from),
            Width::Wide => self.long(),
        }
    }

    fn handle(&mut self) -> Result<Handle, NtStatus> {
        self.pointer().map(Handle)
    }
}

impl<'a> Reader<'a> {
    fn new(bytes: &'a [u8]) -> Self {
        Self {
            bytes,
            width: Width::of_process(),
        }
    }

    fn fields(&'a self) -> FieldReader<'a> {
        self.fields_from(0)
    }

    fn fields_from(&'a self, at: usize) -> FieldReader<'a> {
        FieldReader { reader: self, at }
    }

    fn bytes<const N: usize>(&self, at: usize) -> Result<[u8; N], NtStatus> {
        array(self.bytes, at).ok_or(NtStatus::INVALID_PARAMETER)
    }

    fn half(&self, at: usize) -> Result<u32, NtStatus> {
        self.bytes(at).map(u32::from_le_bytes)
    }

    fn word(&self, at: usize) -> Result<u64, NtStatus> {
        self.bytes(at).map(u64::from_le_bytes)
    }

    fn rest(&self, at: usize) -> &[u8] {
        self.bytes.get(at..).unwrap_or_default()
    }
}

#[derive(Debug)]
struct Transfer {
    parts: Vec<(u64, usize)>,
    flags: i32,
    is_overlapped: bool,
    address_at: Option<(u64, u64)>,
    flags_at: Option<u64>,
    control: Option<(u64, u64)>,
    to: Option<Address>,
    disconnects: bool,
}

impl Transfer {
    fn plain(parts: Vec<(u64, usize)>) -> Self {
        Self {
            parts,
            flags: libc::MSG_NOSIGNAL,
            is_overlapped: true,
            address_at: None,
            flags_at: None,
            control: None,
            to: None,
            disconnects: false,
        }
    }

    fn read(fields: &mut FieldReader) -> Result<Self, NtStatus> {
        const PART_LIMIT: u32 = 1024;
        let width = fields.reader.width;
        let (parts, count) = (fields.pointer()?, fields.half()?);
        if count > PART_LIMIT {
            return Err(NtStatus::INVALID_PARAMETER);
        }
        let part = |index: usize| {
            let part = width.slot(parts, index * 2);
            let len = User::<u32>::new(part).read()?;
            Ok((width.read(width.slot(part, 1))?, len as usize))
        };
        let parts = (0..count as usize)
            .map(part)
            .collect::<Result<_, NtStatus>>()?;
        Ok(Self {
            parts,
            flags: 0,
            is_overlapped: fields.half()? & OVERLAPPED != 0,
            address_at: None,
            flags_at: None,
            control: None,
            to: None,
            disconnects: false,
        })
    }

    fn receiving(fields: &mut FieldReader) -> Result<Self, NtStatus> {
        const URGENT: u32 = 0x40;
        const PEEK: u32 = 0x80;
        const WHOLE: u32 = 0x4000;
        let mut transfer = Self::read(fields)?;
        let flags = fields.half()?;
        for (bit, flag) in [
            (URGENT, libc::MSG_OOB),
            (PEEK, libc::MSG_PEEK),
            (WHOLE, libc::MSG_WAITALL),
        ] {
            if flags & bit != 0 {
                transfer.flags |= flag;
            }
        }
        Ok(transfer)
    }

    fn sending(fields: &mut FieldReader) -> Result<Self, NtStatus> {
        const URGENT: u32 = 0x20;
        let mut transfer = Self::read(fields)?;
        transfer.flags = libc::MSG_NOSIGNAL;
        if fields.half()? & URGENT != 0 {
            transfer.flags |= libc::MSG_OOB;
        }
        Ok(transfer)
    }

    fn read_receiver(
        fields: &mut FieldReader,
        is_plain: bool,
    ) -> Result<Option<Address>, NtStatus> {
        let (len, at) = if is_plain {
            for _request in 0..3 {
                fields.pointer()?;
            }
            let _status = fields.half()?;
            let _information = fields.pointer()?;
            for _unused in 0..2 {
                fields.half()?;
                fields.pointer()?;
            }
            (fields.half()?, fields.pointer()?)
        } else {
            let _flags = fields.half()?;
            (LEN_LIMIT as u32, fields.pointer()?)
        };
        let Some(at) = User::<u8>::new(at).given() else {
            return Ok(None);
        };
        let bytes = at.read_all((len as usize).min(LEN_LIMIT))?;
        Address::from_windows(&bytes).map(Some)
    }

    fn vectors(&self) -> Vec<libc::iovec> {
        self.parts
            .iter()
            .map(|(at, len)| libc::iovec {
                iov_base: *at as *mut _,
                iov_len: *len,
            })
            .collect()
    }

    fn len(&self) -> usize {
        self.parts.iter().map(|(_, len)| len).sum()
    }
}

#[derive(Debug)]
enum Work {
    Receive(Transfer),
    Send { transfer: Transfer, sent: usize },
    Listen,
    Accept(Accept),
    Greet(Greeting),
    Connect { data: Option<(u64, usize)> },
}

impl Width {
    fn accepted(self, address: &Address, is_local: bool) -> Vec<u8> {
        const FAMILY_LEN: usize = size_of::<u16>();
        const ONE: [u8; 4] = 1_u32.to_le_bytes();
        let address = address.to_windows();
        if self == Self::Wide {
            return address;
        }
        let mut bytes = if is_local { ONE.to_vec() } else { Vec::new() };
        bytes.extend(ONE);
        bytes.extend(((address.len() - FAMILY_LEN) as u16).to_le_bytes());
        bytes.extend(address);
        bytes
    }
}

#[derive(Debug)]
struct Accept {
    into: Arc<Object>,
    greeting: Greeting,
}

#[derive(Clone, Copy, Debug)]
struct Greeting {
    width: Width,
    data_len: usize,
    local_len: usize,
    remote_len: usize,
}

#[derive(Debug)]
enum Attempt {
    Done(Result<Progress, NtStatus>),
    Waits,
    GoesOn(Arc<Socket>, Greeting),
}

impl From<Result<Progress, NtStatus>> for Attempt {
    fn from(done: Result<Progress, NtStatus>) -> Self {
        match done {
            Err(WOULD_BLOCK) => Self::Waits,
            done => Self::Done(done),
        }
    }
}

#[derive(Debug)]
struct Waiting {
    request: Arc<Request>,
    work: Work,
}

impl Waiting {
    fn is_own(&self) -> bool {
        std::ptr::eq(&raw const **self.request.process(), Process::current())
    }
}

#[derive(Debug, Default)]
struct Selection {
    event: Option<Arc<Object>>,
    wanted: u32,
    happened: u32,
    statuses: [u32; event::COUNT],
    spent: u32,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
enum Phase {
    #[default]
    Open,
    Listening,
    Connecting,
    Refused,
    Connected,
    Failed(NtStatus),
}

#[derive(Clone, Copy, Debug)]
struct Goal {
    address: Address,
    tries_left: u32,
    next_try: Instant,
}

#[derive(Debug, Default)]
struct State {
    phase: Phase,
    goal: Option<Goal>,
    refusal: Option<NtStatus>,
    selection: Selection,
    awaited_news: u32,
    news: u32,
    polls: Vec<Weak<Poll>>,
    does_not_wait: bool,
    context: Vec<u8>,
    accepted: HashMap<u32, OwnedFd>,
    next_accepted: u32,
    local_name: Option<Address>,
    remote_name: Option<Address>,
}

impl State {
    fn waiting_polls(&mut self) -> Vec<Arc<Poll>> {
        let mut waiting = Vec::new();
        self.polls.retain(|poll| {
            let poll = poll.upgrade().filter(|poll| poll.request.is_pending());
            let is_waiting = poll.is_some();
            waiting.extend(poll);
            is_waiting
        });
        waiting
    }
}

#[derive(Debug)]
pub(super) struct Socket {
    number: u64,
    file: Descriptor,
    is_datagram: bool,
    receiving: Mutex<VecDeque<Waiting>>,
    sending: Mutex<VecDeque<Waiting>>,
    state: Mutex<State>,
}

#[derive(Debug)]
pub(super) struct Poll {
    number: u64,
    end: Option<Instant>,
    request: Arc<Request>,
    entries: Vec<(u64, u32, Arc<Object>)>,
    limit: [u8; 8],
    width: Width,
}

#[derive(Debug)]
struct Helper;

#[derive(Debug)]
struct Connect {
    socket: Handle,
    address: Address,
}

impl Connect {
    fn read(input: &Reader) -> Result<Self, NtStatus> {
        let mut fields = input.fields();
        let _is_shared = fields.half()?;
        let _root = fields.handle()?;
        let socket = fields.handle()?;
        Ok(Self {
            socket,
            address: Address::from_windows(input.rest(fields.at))?,
        })
    }
}

pub(super) fn open(opening: &Opening) -> Result<Arc<dyn Device>, NtStatus> {
    let Some((_, packet)) = opening.attributes.first() else {
        return Ok(Arc::new(Helper));
    };
    let packet = Reader::new(packet);
    let part = |at: usize| packet.half(at).map(|value| value as i32);
    let (family, kind, protocol) = (part(8)?, part(12)?, part(16)?);
    Socket::new(family, kind, protocol).map(|socket| Arc::new(Shared(socket)) as Arc<dyn Device>)
}

impl Socket {
    fn new(family: i32, kind: i32, protocol: i32) -> Result<Arc<Self>, NtStatus> {
        const STREAM: i32 = 1;
        const RAW: i32 = 3;
        let family = family_from(family)?;
        let host_kind = match kind {
            STREAM => libc::SOCK_STREAM,
            RAW => libc::SOCK_RAW,
            _ => libc::SOCK_DGRAM,
        };
        let flags = libc::SOCK_CLOEXEC | libc::SOCK_NONBLOCK;
        let protocol = if family == libc::AF_UNIX { 0 } else { protocol };
        let mut file = unsafe { libc::socket(family, host_kind | flags, protocol) };
        let is_ping = kind == RAW && matches!(protocol, libc::IPPROTO_ICMP | libc::IPPROTO_ICMPV6);
        if file < 0 && is_ping {
            file = unsafe { libc::socket(family, libc::SOCK_DGRAM | flags, protocol) };
        }
        if file < 0 {
            return Err(failed());
        }
        let file = unsafe { OwnedFd::from_raw_fd(file) };
        if family == libc::AF_INET6 {
            options::keep_to_version_6(file.as_raw_fd())?;
        }
        Ok(Self::with(file, host_kind != libc::SOCK_STREAM))
    }

    fn with(file: OwnedFd, is_datagram: bool) -> Arc<Self> {
        static NEXT: AtomicU32 = AtomicU32::new(1);
        let own = u64::from(std::process::id()) << 32;
        Arc::new(Self {
            number: own | u64::from(NEXT.fetch_add(1, Ordering::Relaxed)),
            file: file.into(),
            is_datagram,
            receiving: Mutex::default(),
            sending: Mutex::default(),
            state: Mutex::default(),
        })
    }

    fn raw(&self) -> Result<RawFd, NtStatus> {
        self.file
            .get()
            .map(|file| file.as_raw_fd())
            .map_err(|_| NtStatus::INVALID_HANDLE)
    }

    fn local_address(&self) -> Result<Address, NtStatus> {
        if let Some(name) = self.state.lock().local_name {
            return Ok(name);
        }
        let file = self.raw()?;
        Address::filled(|at, len| unsafe { libc::getsockname(file, at, len) })
            .map(|(address, _)| address.without_host_name())
            .map_err(|_| failed())
    }

    fn remote_address(&self) -> Result<Address, NtStatus> {
        let file = self.raw()?;
        let (address, _) = Address::filled(|at, len| unsafe { libc::getpeername(file, at, len) })
            .map_err(|_| failed())?;
        let name = self.state.lock().remote_name;
        Ok(name.unwrap_or_else(|| address.without_host_name()))
    }

    fn attempt(&self, work: &mut Work) -> Attempt {
        let done = match work {
            Work::Receive(transfer) => self.receive(transfer),
            Work::Send { transfer, sent } => self.send(transfer, sent),
            Work::Listen => self.take_connection().map(|(file, address)| {
                let mut state = self.state.lock();
                state.next_accepted += 1;
                let number = state.next_accepted;
                state.accepted.insert(number, file);
                let mut bytes = number.to_le_bytes().to_vec();
                bytes.extend(address.to_windows());
                Progress::done(bytes)
            }),
            Work::Accept(accept) => return self.accept_into(accept),
            Work::Greet(greeting) => self.greet(greeting),
            Work::Connect { data } => self.finish_connecting(*data),
        };
        done.into()
    }

    fn receive(&self, transfer: &Transfer) -> Result<Progress, NtStatus> {
        let mut vectors = transfer.vectors();
        let mut from = [0u8; LEN_LIMIT];
        let mut control = [0u8; 256];
        let mut message: libc::msghdr = unsafe { std::mem::zeroed() };
        message.msg_iov = vectors.as_mut_ptr();
        message.msg_iovlen = vectors.len();
        if transfer.address_at.is_some() {
            message.msg_name = from.as_mut_ptr().cast();
            message.msg_namelen = LEN_LIMIT as u32;
        }
        if transfer.control.is_some() {
            message.msg_control = control.as_mut_ptr().cast();
            message.msg_controllen = control.len();
        }
        let flags = transfer.flags | libc::MSG_DONTWAIT;
        let count = unsafe { libc::recvmsg(self.raw()?, &raw mut message, flags) };
        if count < 0 {
            return Err(failed());
        }
        if let Some((at, len_at)) = transfer.address_at {
            let address = Address::from_linux(&from[..message.msg_namelen as usize]).to_windows();
            let room = User::<u32>::new(len_at).read().unwrap_or_default() as usize;
            if at != 0 {
                User::new(at).write_all(&address[..address.len().min(room)])?;
            }
            if len_at != 0 {
                User::new(len_at).write(address.len() as u32)?;
            }
        }
        if let Some((at, len_at)) = transfer.control {
            let sender = Address::from_linux(&from[..message.msg_namelen as usize]);
            let link = way::link_to_resolver(self.raw()?, &sender)?;
            let records = translate_control(&message, link, Width::of_process());
            let room = User::<u32>::new(len_at).read().unwrap_or_default() as usize;
            let len = records.len().min(room);
            User::new(at).write_all(&records[..len])?;
            User::new(len_at).write(len as u32)?;
        }
        let is_cut = message.msg_flags & libc::MSG_TRUNC != 0;
        if let Some(at) = transfer.flags_at {
            const TRUNCATED: u32 = 0x100;
            User::new(at).write(if is_cut { TRUNCATED } else { 0 })?;
        }
        if is_cut && self.is_datagram {
            return Ok(Progress::Partly(count as usize));
        }
        Ok(Progress::Moved(count as usize))
    }

    fn send(&self, transfer: &Transfer, sent: &mut usize) -> Result<Progress, NtStatus> {
        let whole = transfer.len();
        let _way = match &transfer.to {
            Some(to) => Some(Way::to(self.raw()?, to)?),
            None => None,
        };
        loop {
            let mut skipped = *sent;
            let mut vectors = transfer.vectors();
            for vector in &mut vectors {
                let skip = skipped.min(vector.iov_len);
                vector.iov_base = unsafe { vector.iov_base.byte_add(skip) };
                vector.iov_len -= skip;
                skipped -= skip;
            }
            let mut message: libc::msghdr = unsafe { std::mem::zeroed() };
            message.msg_iov = vectors.as_mut_ptr();
            message.msg_iovlen = vectors.len();
            if let Some(to) = &transfer.to {
                message.msg_name = to.pointer().cast_mut().cast();
                message.msg_namelen = to.len();
            }
            let flags = transfer.flags | libc::MSG_DONTWAIT;
            let count = unsafe { libc::sendmsg(self.raw()?, &raw const message, flags) };
            if count < 0 {
                let status = failed();
                let is_enough = *sent > 0 && !transfer.is_overlapped && self.does_not_wait();
                return if status == WOULD_BLOCK && is_enough {
                    Ok(Progress::Moved(*sent))
                } else {
                    Err(status)
                };
            }
            *sent += count as usize;
            if *sent >= whole || self.is_datagram {
                if transfer.disconnects {
                    unsafe { libc::shutdown(self.raw()?, libc::SHUT_WR) };
                }
                return Ok(Progress::Moved(*sent));
            }
        }
    }

    fn does_not_wait(&self) -> bool {
        self.state.lock().does_not_wait
    }

    fn take_connection(&self) -> Result<(OwnedFd, Address), NtStatus> {
        let listener = self.raw()?;
        let flags = libc::SOCK_CLOEXEC | libc::SOCK_NONBLOCK;
        let (address, file) =
            Address::filled(|at, len| unsafe { libc::accept4(listener, at, len, flags) })
                .map_err(|_| failed())?;
        Ok((
            unsafe { OwnedFd::from_raw_fd(file) },
            address.without_host_name(),
        ))
    }

    fn become_connection(
        &self,
        file: &OwnedFd,
        local_name: Option<Address>,
    ) -> Result<(), NtStatus> {
        let flags = libc::O_CLOEXEC;
        if let Ok(reactor) = reactor::current() {
            reactor.forget(self);
        }
        if unsafe { libc::dup3(file.as_raw_fd(), self.raw()?, flags) } < 0 {
            return Err(failed());
        }
        let mut state = self.state.lock();
        state.phase = Phase::Connected;
        state.local_name = local_name;
        Ok(())
    }

    fn accept_into(&self, accept: &Accept) -> Attempt {
        let taken = self.take_connection().and_then(|(file, _)| {
            let socket = socket_behind(&accept.into)?;
            let local_name = self.state.lock().local_name;
            socket.become_connection(&file, local_name)?;
            Ok(socket)
        });
        let socket = match taken {
            Ok(socket) => socket,
            Err(status) => return Err(status).into(),
        };
        match socket.greet(&accept.greeting).into() {
            Attempt::Waits => Attempt::GoesOn(socket, accept.greeting),
            done => done,
        }
    }

    fn greet(&self, greeting: &Greeting) -> Result<Progress, NtStatus> {
        let Greeting {
            width,
            data_len,
            local_len,
            remote_len,
        } = *greeting;
        let mut bytes = vec![0; data_len + local_len + remote_len];
        let mut received = 0;
        if data_len > 0 {
            let at = bytes.as_mut_ptr().cast();
            let count = unsafe { libc::recv(self.raw()?, at, data_len, libc::MSG_DONTWAIT) };
            if count < 0 {
                return Err(failed());
            }
            received = count as usize;
        }
        let local = width.accepted(&self.local_address()?, true);
        let remote = width.accepted(&self.remote_address()?, false);
        let (_, addresses) = bytes.split_at_mut(data_len);
        let (local_room, remote_room) = addresses.split_at_mut(local_len);
        for (room, address) in [(local_room, local), (remote_room, remote)] {
            let len = address.len().min(room.len());
            room[..len].copy_from_slice(&address[..len]);
            if width == Width::Wide
                && let Some(end) = room.last_chunk_mut()
            {
                *end = (len as u16).to_le_bytes();
            }
        }
        Ok(Progress::Filled {
            bytes,
            count: received,
        })
    }

    fn connect(
        self: &Arc<Self>,
        address: &Address,
        data: Option<(u64, usize)>,
        request: &Arc<Request>,
    ) -> Result<Progress, NtStatus> {
        match self.start_connecting(address) {
            Ok(()) | Err(WOULD_BLOCK) => {}
            Err(status) => {
                self.note_refused(status);
                return Err(status);
            }
        }
        let done = self.perform(Work::Connect { data }, request, true);
        self.select_if_wanted();
        done
    }

    fn start_connecting(&self, address: &Address) -> Result<(), NtStatus> {
        if address.is_unspecified() {
            return Err(NtStatus(0xc000_0141));
        }
        let host = unix::host(address)?;
        self.limit_connecting(Some(LONGEST_CONNECTING));
        Way::to(self.raw()?, address)?.keep();
        let is_local = address.unix_path().is_some();
        let mut state = self.state.lock();
        state.refusal = None;
        state.remote_name = is_local.then_some(*address);
        state.goal = (!self.is_datagram && !is_local).then(|| Goal {
            address: *address,
            tries_left: TRIES_AGAIN,
            next_try: Instant::now(),
        });
        self.try_connecting(&mut state, &host.address)
    }

    fn try_connecting(&self, state: &mut State, address: &Address) -> Result<(), NtStatus> {
        let connected = unsafe { libc::connect(self.raw()?, address.pointer(), address.len()) };
        let error = std::io::Error::last_os_error().raw_os_error();
        if connected == 0 {
            state.phase = Phase::Connected;
            self.limit_connecting(None);
            return Ok(());
        }
        match error {
            Some(libc::EINPROGRESS) => {
                state.phase = Phase::Connecting;
                Err(WOULD_BLOCK)
            }
            error => Err(self.try_again_later(state, error.unwrap_or_default())),
        }
    }

    fn try_again_later(&self, state: &mut State, error: i32) -> NtStatus {
        let goal = state
            .goal
            .as_mut()
            .filter(|goal| error == libc::ECONNREFUSED && goal.tries_left > 0);
        let (Some(goal), Ok(reactor)) = (goal, reactor::current()) else {
            return status_of(error);
        };
        goal.tries_left -= 1;
        goal.next_try = Instant::now() + BETWEEN_TRIES;
        reactor.advance_at(goal.next_try, self.number);
        state.phase = Phase::Refused;
        WOULD_BLOCK
    }

    fn note_refused(&self, status: NtStatus) {
        let polls = {
            let mut state = self.state.lock();
            if !matches!(state.phase, Phase::Open | Phase::Failed(_)) {
                return;
            }
            state.refusal = Some(status);
            state.waiting_polls()
        };
        for poll in polls {
            poll.check();
        }
    }

    fn limit_connecting(&self, limit: Option<Duration>) {
        if self.is_datagram {
            return;
        }
        let limited = self
            .raw()
            .and_then(|file| options::limit_unanswered(file, limit));
        if let Err(status) = limited {
            tracing::debug!(%status, "failed to limit connecting");
        }
    }

    fn settle_connecting(&self) -> Result<(), NtStatus> {
        let file = self.raw()?;
        let mut state = self.state.lock();
        match (state.phase, state.goal) {
            (Phase::Connecting, _) => {}
            (Phase::Refused, Some(goal)) => {
                if Instant::now() < goal.next_try {
                    return Err(WOULD_BLOCK);
                }
                let tried = self.try_connecting(&mut state, &goal.address);
                if let Err(status) = tried
                    && status != WOULD_BLOCK
                {
                    state.phase = Phase::Failed(status);
                }
                return tried;
            }
            (Phase::Failed(status), _) => return Err(status),
            _ => return Ok(()),
        }
        let mut poll = libc::pollfd {
            fd: file,
            events: libc::POLLOUT,
            revents: 0,
        };
        if unsafe { libc::poll(&raw mut poll, 1, 0) } == 0 {
            return Err(WOULD_BLOCK);
        }
        let mut error = 0;
        let mut len = size_of::<i32>() as libc::socklen_t;
        let at = (&raw mut error).cast();
        unsafe {
            libc::getsockopt(file, libc::SOL_SOCKET, libc::SO_ERROR, at, &raw mut len);
        }
        if error == 0 {
            state.phase = Phase::Connected;
            self.limit_connecting(None);
            return Ok(());
        }
        let status = self.try_again_later(&mut state, error);
        if status != WOULD_BLOCK {
            state.phase = Phase::Failed(status);
        }
        Err(status)
    }

    fn finish_connecting(&self, data: Option<(u64, usize)>) -> Result<Progress, NtStatus> {
        self.settle_connecting()?;
        let file = self.raw()?;
        let Some((at, len)) = data.filter(|(_, len)| *len > 0) else {
            return Ok(Progress::Moved(0));
        };
        let count = unsafe { libc::send(file, at as *const _, len, libc::MSG_NOSIGNAL) };
        if count < 0 {
            return Err(failed());
        }
        Ok(Progress::Moved(count as usize))
    }

    fn perform(
        self: &Arc<Self>,
        mut work: Work,
        request: &Arc<Request>,
        may_wait: bool,
    ) -> Result<Progress, NtStatus> {
        let enables = match &work {
            Work::Receive(_) | Work::Greet(_) => event::RECEIVE | event::URGENT,
            Work::Send { .. } => event::SEND,
            Work::Listen | Work::Accept(_) => event::ACCEPT,
            Work::Connect { .. } => 0,
        };
        let mut line = self.line(&work).lock();
        line.retain(|waiting| waiting.request.is_pending());
        if !line.iter().any(Waiting::is_own) {
            match self.attempt(&mut work) {
                Attempt::Done(done) => {
                    drop(line);
                    self.enable(enables & !event::SEND);
                    return done;
                }
                Attempt::GoesOn(socket, greeting) => {
                    drop(line);
                    self.enable(enables);
                    request.defer();
                    socket.queue(Work::Greet(greeting), request);
                    return Ok(Progress::Pending);
                }
                Attempt::Waits => {}
            }
        }
        if !may_wait {
            drop(line);
            self.enable(enables);
            return Err(WOULD_BLOCK);
        }
        request.defer();
        line.push_back(Waiting {
            request: request.clone(),
            work,
        });
        drop(line);
        self.watch_for(request);
        Ok(Progress::Pending)
    }

    fn line(&self, work: &Work) -> &Mutex<VecDeque<Waiting>> {
        match work {
            Work::Send { .. } | Work::Connect { .. } => &self.sending,
            Work::Receive(_) | Work::Listen | Work::Accept(_) | Work::Greet(_) => &self.receiving,
        }
    }

    fn queue(self: &Arc<Self>, work: Work, request: &Arc<Request>) {
        let line = self.line(&work);
        line.lock().push_back(Waiting {
            request: request.clone(),
            work,
        });
        self.watch_for(request);
    }

    fn enable(self: &Arc<Self>, events: u32) {
        let mut state = self.state.lock();
        let is_selected = state.selection.event.is_some();
        state.selection.spent &= !events;
        drop(state);
        if is_selected && events != 0 {
            self.select();
        }
    }

    fn ready(&self, wanted: u32) -> (u32, NtStatus) {
        let (events, status) = self.ready_by_phase(wanted);
        let (news, refusal) = {
            let state = self.state.lock();
            (state.news & wanted, state.refusal)
        };
        let events = events | news;
        match refusal.filter(|_| wanted & event::CONNECT_FAIL != 0) {
            Some(refusal) => (events | event::CONNECT_FAIL, refusal),
            None => (events, status),
        }
    }

    fn ready_by_phase(&self, wanted: u32) -> (u32, NtStatus) {
        let Ok(file) = self.raw() else {
            return (event::LOCAL_CLOSE, NtStatus::SUCCESS);
        };
        let phase = self.state.lock().phase;
        let mut poll = libc::pollfd {
            fd: file,
            events: libc::POLLIN | libc::POLLOUT | libc::POLLRDHUP | libc::POLLPRI,
            revents: 0,
        };
        unsafe { libc::poll(&raw mut poll, 1, 0) };
        let has = |bit: i16| poll.revents & bit != 0;
        let mut events = 0;
        let mut status = NtStatus::SUCCESS;
        if matches!(phase, Phase::Connecting | Phase::Refused) {
            match self.settle_connecting() {
                Ok(()) => events |= event::CONNECT | event::SEND,
                Err(WOULD_BLOCK) => return (0, status),
                Err(error) => {
                    return (event::CONNECT_FAIL & wanted, error);
                }
            }
        } else if phase == Phase::Connected {
            events |= event::CONNECT;
        } else if let Phase::Failed(status) = phase {
            return (event::CONNECT_FAIL & wanted, status);
        } else if phase == Phase::Open && !self.is_datagram {
            return (0, status);
        }
        if has(libc::POLLIN) {
            events |= if phase == Phase::Listening {
                event::ACCEPT
            } else {
                event::RECEIVE
            };
        }
        if has(libc::POLLPRI) {
            events |= event::URGENT;
        }
        if has(libc::POLLOUT) && phase != Phase::Listening {
            events |= event::SEND;
        }
        if has(libc::POLLERR) && !self.is_datagram {
            events |= event::ABORT;
            status = NtStatus(0xc000_020d);
        } else if has(libc::POLLRDHUP) || has(libc::POLLHUP) {
            events |= event::DISCONNECT;
        }
        (events & wanted, status)
    }

    fn select_if_wanted(self: &Arc<Self>) {
        let is_wanted = self.state.lock().selection.event.is_some();
        if is_wanted {
            self.select();
        }
    }

    fn select(self: &Arc<Self>) {
        let wanted = {
            let state = self.state.lock();
            state.selection.wanted & !state.selection.spent
        };
        let (events, status) = self.ready(wanted);
        let mut state = self.state.lock();
        let selection = &mut state.selection;
        let new = events & !selection.spent;
        if new != 0 {
            selection.happened |= new;
            selection.spent |= new;
            for (bit, known) in selection.statuses.iter_mut().enumerate() {
                if new & 1 << bit != 0 {
                    *known = match 1 << bit {
                        event::ABORT | event::CONNECT_FAIL => status.0,
                        _ => 0,
                    };
                }
            }
            if let Some(event) = &selection.event {
                let _ = event.expect::<Event>().and_then(Event::set);
            }
        }
        drop(state);
        if let Err(status) = self.watch() {
            tracing::warn!(%status, "failed to select events of socket");
        }
    }

    fn watch(self: &Arc<Self>) -> Result<(), NtStatus> {
        reactor::current()?.watch(self)
    }

    fn watch_for(self: &Arc<Self>, request: &Request) {
        if let Err(status) = self.watch() {
            request.finish(Err(status));
        }
    }

    fn advance_line(&self, line: &Mutex<VecDeque<Waiting>>) {
        let mut line = line.lock();
        let mut at = 0;
        while let Some(waiting) = line.get_mut(at) {
            if !waiting.is_own() {
                at += 1;
                continue;
            }
            if !waiting.request.begin_try() {
                line.remove(at);
                continue;
            }
            let attempt = self.attempt(&mut waiting.work);
            if matches!(attempt, Attempt::Waits) && waiting.request.give_back() {
                return;
            }
            let Some(Waiting { request, .. }) = line.remove(at) else {
                return;
            };
            match attempt {
                Attempt::Done(done) => request.conclude(done),
                Attempt::GoesOn(socket, greeting) => {
                    if request.give_back() {
                        socket.queue(Work::Greet(greeting), &request);
                    }
                }
                Attempt::Waits => {}
            }
        }
    }

    fn advance(self: &Arc<Self>) {
        self.advance_line(&self.receiving);
        self.advance_line(&self.sending);
        let polls = self.state.lock().waiting_polls();
        for poll in polls {
            poll.check();
        }
        self.select_if_wanted();
    }

    fn await_news(
        self: &Arc<Self>,
        input: &Reader,
        request: &Arc<Request>,
    ) -> Result<Progress, NtStatus> {
        let mut fields = input.fields();
        let _handle = fields.handle()?;
        let (_input, _input_len) = (fields.pointer()?, fields.half()?);
        let _call = fields.half()?;
        let (flags, event) = (fields.half()?, fields.half()?);
        if flags & OVERLAPPED != 0 || !self.does_not_wait() {
            return network::await_change(request);
        }
        {
            let mut state = self.state.lock();
            state.awaited_news |= event;
            state.news &= !event;
            state.selection.spent &= !event;
        }
        let listener: Weak<Self> = Arc::downgrade(self);
        network::tell_change(listener)?;
        Err(WOULD_BLOCK)
    }

    fn bind(&self, input: &Reader) -> Result<Progress, NtStatus> {
        const REUSES: u32 = 1;
        let address = Address::from_windows(input.rest(4))?;
        let file = self.raw()?;
        if input.half(0)? == REUSES || !self.is_datagram {
            let on = 1i32;
            unsafe {
                libc::setsockopt(
                    file,
                    libc::SOL_SOCKET,
                    libc::SO_REUSEADDR,
                    (&raw const on).cast(),
                    size_of::<i32>() as libc::socklen_t,
                );
            }
        }
        let host = unix::host(&address)?;
        if unsafe { libc::bind(file, host.address.pointer(), host.address.len()) } != 0 {
            return Err(failed());
        }
        if address.unix_path().is_some() {
            self.state.lock().local_name = Some(address);
        }
        Ok(Progress::done(self.local_address()?.to_windows()))
    }

    fn disconnect(&self, mode: u32) -> Result<Progress, NtStatus> {
        const SENDING: u32 = 1;
        const RECEIVING: u32 = 2;
        const AT_ONCE: u32 = 4;
        let file = self.raw()?;
        if mode & (SENDING | AT_ONCE) != 0 {
            unsafe { libc::shutdown(file, libc::SHUT_WR) };
        }
        if mode & RECEIVING != 0 && mode & SENDING != 0 {
            unsafe { libc::shutdown(file, libc::SHUT_RDWR) };
        }
        Ok(Progress::done(Vec::new()))
    }

    fn option(&self, input: &Reader, capacity: usize) -> Result<Progress, NtStatus> {
        const SET: u32 = 1;
        const GET: u32 = 2;
        const CONTROL: u32 = 3;
        const BYTES_TO_READ: u32 = 0x4004_667f;
        const KEEP_ALIVE: u32 = 0x9800_0004;
        const SORT_ADDRESSES: u32 = 0xc800_0019;
        const LONGEST: u64 = 0x1_0000;
        let mut fields = input.fields();
        let (kind, level, name) = (fields.half()?, fields.half()?, fields.half()?);
        let _is_for_endpoint = fields.half()?;
        let value = User::<u8>::new(fields.pointer()?);
        let len = fields.pointer()?.min(LONGEST) as usize;
        let value = match value.given() {
            Some(value) => value.read_all(len)?,
            None => Vec::new(),
        };
        let file = self.raw()?;
        match (kind, name) {
            (SET, name) => {
                options::set(file, level, name, &value)?;
                Ok(Progress::done(Vec::new()))
            }
            (GET, name) => options::get(file, level, name, capacity).map(Progress::done),
            (CONTROL, BYTES_TO_READ) => {
                Ok(Progress::done(self.waiting_len()?.to_le_bytes().to_vec()))
            }
            (CONTROL, KEEP_ALIVE) => {
                let value = Reader::new(&value);
                let seconds = |at: usize| Ok::<_, NtStatus>((value.half(at)? / 1000).max(1));
                options::set(file, 0xffff, 8, &value.half(0)?.to_le_bytes())?;
                options::set(file, 6, 3, &seconds(4)?.to_le_bytes())?;
                options::set(file, 6, 17, &seconds(8)?.to_le_bytes())?;
                Ok(Progress::done(Vec::new()))
            }
            (CONTROL, SORT_ADDRESSES) => Ok(Progress::done(value)),
            (kind, name) => {
                tracing::debug!(
                    kind,
                    level,
                    name = format_args!("{name:#x}"),
                    "socket control"
                );
                Ok(Progress::done(Vec::new()))
            }
        }
    }

    fn waiting_len(&self) -> Result<u32, NtStatus> {
        let mut len = 0i32;
        let asked = unsafe { libc::ioctl(self.raw()?, libc::FIONREAD, &raw mut len) };
        if asked < 0 {
            return Err(failed());
        }
        Ok(len as u32)
    }

    fn select_events(self: &Arc<Self>, input: &Reader) -> Result<Progress, NtStatus> {
        let mut fields = input.fields();
        let (event, wanted) = (fields.handle()?, fields.half()?);
        let event = if event.is_null() {
            None
        } else {
            let object = Process::current().handles.get(event)?;
            object.expect::<Event>()?;
            Some(object)
        };
        let mut state = self.state.lock();
        state.selection = Selection {
            wanted: if event.is_some() { wanted } else { 0 },
            event,
            ..Selection::default()
        };
        let is_selected = state.selection.event.is_some();
        drop(state);
        if is_selected {
            self.select();
        }
        Ok(Progress::done(Vec::new()))
    }

    fn take_events(&self, event: Handle) -> Result<Progress, NtStatus> {
        if !event.is_null() {
            let object = Process::current().handles.get(event)?;
            object.expect::<Event>()?.reset()?;
        }
        let mut state = self.state.lock();
        let happened = std::mem::take(&mut state.selection.happened);
        let mut bytes = happened.to_le_bytes().to_vec();
        for status in state.selection.statuses {
            bytes.extend(status.to_le_bytes());
        }
        Ok(Progress::done(bytes))
    }

    fn information(&self, input: &Reader) -> Result<Progress, NtStatus> {
        const SEND_LIMIT: u32 = 3;
        const SENDS_PENDING: u32 = 4;
        const RECEIVE_WINDOW: u32 = 6;
        const SEND_WINDOW: u32 = 7;
        const CONNECT_TIME: u32 = 8;
        const DATAGRAM_LIMIT: u32 = 65_507;
        let kind = input.half(0)?;
        let value = match kind {
            SEND_LIMIT if self.is_datagram => DATAGRAM_LIMIT,
            SEND_LIMIT => u32::MAX,
            SENDS_PENDING => self.sending.lock().len() as u32,
            RECEIVE_WINDOW | SEND_WINDOW => 0x1_0000,
            CONNECT_TIME if self.state.lock().phase == Phase::Connected => 0,
            CONNECT_TIME => u32::MAX,
            _ => 0,
        };
        let mut bytes = kind.to_le_bytes().to_vec();
        bytes.extend([0; 4]);
        bytes.extend(u64::from(value).to_le_bytes());
        Ok(Progress::done(bytes))
    }

    fn change_information(&self, input: &Reader) -> Result<Progress, NtStatus> {
        const DOES_NOT_WAIT: u32 = 2;
        if input.half(0)? == DOES_NOT_WAIT {
            let [value] = input.bytes(8)?;
            self.state.lock().does_not_wait = value != 0;
        }
        Ok(Progress::done(Vec::new()))
    }

    fn give_connection(&self, input: &Reader) -> Result<Progress, NtStatus> {
        let mut fields = input.fields_from(4);
        let (number, into) = (fields.half()?, fields.handle()?);
        let (file, local_name) = {
            let mut state = self.state.lock();
            (state.accepted.remove(&number), state.local_name)
        };
        let file = file.ok_or(NtStatus::INVALID_PARAMETER)?;
        let object = Process::current().handles.get(into)?;
        let socket = socket_behind(&object)?;
        socket.become_connection(&file, local_name)?;
        socket.select_if_wanted();
        Ok(Progress::done(Vec::new()))
    }
}

fn translate_control(message: &libc::msghdr, link: Option<u32>, width: Width) -> Vec<u8> {
    const NUMBERS_LEN: usize = 8;
    let begin = |bytes: &mut Vec<u8>, data_len: usize| {
        let len = width.slot(0, 1) as usize + NUMBERS_LEN + data_len;
        width.append(bytes, len as u64);
    };
    const PACKET_INFORMATION: u32 = 19;
    let mut bytes = Vec::new();
    let mut at = unsafe { libc::CMSG_FIRSTHDR(message) };
    while !at.is_null() {
        let header = unsafe { &*at };
        let data = unsafe { libc::CMSG_DATA(at) };
        if (header.cmsg_level, header.cmsg_type) == (libc::IPPROTO_IP, libc::IP_PKTINFO) {
            let known = unsafe { data.cast::<libc::in_pktinfo>().read_unaligned() };
            begin(&mut bytes, 8);
            bytes.extend(0u32.to_le_bytes());
            bytes.extend(PACKET_INFORMATION.to_le_bytes());
            bytes.extend(known.ipi_addr.s_addr.to_ne_bytes());
            bytes.extend(link.unwrap_or(known.ipi_ifindex as u32).to_le_bytes());
        } else if (header.cmsg_level, header.cmsg_type) == (libc::IPPROTO_IPV6, libc::IPV6_PKTINFO)
        {
            let known = unsafe { data.cast::<libc::in6_pktinfo>().read_unaligned() };
            begin(&mut bytes, 20);
            bytes.extend((libc::IPPROTO_IPV6 as u32).to_le_bytes());
            bytes.extend(PACKET_INFORMATION.to_le_bytes());
            bytes.extend(known.ipi6_addr.s6_addr);
            bytes.extend(known.ipi6_ifindex.to_le_bytes());
            bytes.resize(bytes.len().next_multiple_of(width.slot(0, 1) as usize), 0);
        }
        at = unsafe { libc::CMSG_NXTHDR(message, at) };
    }
    bytes
}

fn socket_behind(object: &Arc<Object>) -> Result<Arc<Socket>, NtStatus> {
    let Object::File(file) = &**object else {
        return Err(NtStatus::OBJECT_TYPE_MISMATCH);
    };
    let device: Arc<dyn std::any::Any + Send + Sync> =
        file.device().ok_or(NtStatus::INVALID_HANDLE)?.clone();
    device
        .downcast::<Shared>()
        .map(|shared| shared.0.clone())
        .map_err(|_| NtStatus::INVALID_HANDLE)
}

impl network::Listener for Socket {
    fn hear_change(self: Arc<Self>) {
        {
            let mut state = self.state.lock();
            state.news |= std::mem::take(&mut state.awaited_news);
        }
        self.advance();
    }
}

#[derive(Debug)]
struct Shared(Arc<Socket>);

fn told_later(
    done: Result<Progress, NtStatus>,
    request: &Arc<Request>,
) -> Result<Progress, NtStatus> {
    if !matches!(done, Ok(Progress::Pending)) {
        request.defer();
        request.finish(done);
    }
    Ok(Progress::Pending)
}

impl Device for Shared {
    fn kind(&self) -> u32 {
        FILE_DEVICE_NAMED_PIPE
    }

    fn read(&self, request: &Arc<Request>) -> Result<Progress, NtStatus> {
        let work = Work::Receive(self.plain(request, 0));
        self.0.perform(work, request, true)
    }

    fn write(&self, bytes: Vec<u8>, request: &Arc<Request>) -> Result<Progress, NtStatus> {
        drop(bytes);
        let transfer = self.plain(request, libc::MSG_NOSIGNAL);
        self.0
            .perform(Work::Send { transfer, sent: 0 }, request, true)
    }

    #[allow(clippy::too_many_lines)]
    fn control(&self, call: Control, request: &Arc<Request>) -> Result<Progress, NtStatus> {
        let socket = &self.0;
        let input = Reader::new(&call.input);
        let may_wait = |transfer: &Transfer| transfer.is_overlapped || !socket.does_not_wait();
        match call.code {
            code::BIND => socket.bind(&input),
            code::CONNECT => socket.connect(&Connect::read(&input)?.address, None, request),
            code::SUPER_CONNECT => {
                const ADDRESS_AT: usize = 10;
                let address = Address::from_windows(input.rest(ADDRESS_AT))?;
                let data = Some((request.buffer(), request.capacity()));
                told_later(socket.connect(&address, data, request), request)
            }
            code::START_LISTEN => {
                let count = input.half(4)?.min(i32::MAX as u32) as i32;
                if unsafe { libc::listen(socket.raw()?, count) } != 0 {
                    return Err(failed());
                }
                socket.state.lock().phase = Phase::Listening;
                socket.enable(event::ACCEPT);
                Ok(Progress::done(Vec::new()))
            }
            code::WAIT_FOR_LISTEN | code::WAIT_FOR_LISTEN_LIFO => {
                socket.perform(Work::Listen, request, !socket.does_not_wait())
            }
            code::ACCEPT => socket.give_connection(&input),
            code::SUPER_ACCEPT => {
                let mut fields = input.fields_from(4);
                let accept = Accept {
                    into: Process::current().handles.get(fields.handle()?)?,
                    greeting: Greeting {
                        width: fields.reader.width,
                        data_len: fields.half()? as usize,
                        local_len: fields.half()? as usize,
                        remote_len: fields.half()? as usize,
                    },
                };
                told_later(socket.perform(Work::Accept(accept), request, true), request)
            }
            code::RECEIVE => {
                let transfer = Transfer::receiving(&mut input.fields())?;
                let may_wait = may_wait(&transfer);
                socket.perform(Work::Receive(transfer), request, may_wait)
            }
            code::RECEIVE_DATAGRAM | code::RECEIVE_MESSAGE => {
                let mut fields = input.fields();
                let mut transfer = Transfer::receiving(&mut fields)?;
                transfer.address_at = Some((fields.pointer()?, fields.pointer()?));
                if call.code == code::RECEIVE_MESSAGE {
                    transfer.control = Some((fields.pointer()?, fields.pointer()?));
                    transfer.flags_at = Some(fields.pointer()?);
                }
                let may_wait = may_wait(&transfer);
                socket.perform(Work::Receive(transfer), request, may_wait)
            }
            code::SEND => {
                let transfer = Transfer::sending(&mut input.fields())?;
                let may_wait = may_wait(&transfer);
                socket.perform(Work::Send { transfer, sent: 0 }, request, may_wait)
            }
            code::SEND_DATAGRAM | code::SEND_MESSAGE => {
                let mut fields = input.fields();
                let mut transfer = Transfer::read(&mut fields)?;
                transfer.flags = libc::MSG_NOSIGNAL;
                let is_plain = call.code == code::SEND_DATAGRAM;
                transfer.to = Transfer::read_receiver(&mut fields, is_plain)?;
                let may_wait = may_wait(&transfer);
                socket.perform(Work::Send { transfer, sent: 0 }, request, may_wait)
            }
            code::POLL => start_poll(&input, request),
            code::DISCONNECT => socket.disconnect(input.half(0)?),
            code::SUPER_DISCONNECT => told_later(socket.disconnect(input.half(0)?), request),
            code::GET_ADDRESS => Ok(Progress::done(socket.local_address()?.to_windows())),
            code::GET_REMOTE_ADDRESS => Ok(Progress::done(socket.remote_address()?.to_windows())),
            code::QUERY_RECEIVE => {
                let mut bytes = socket.waiting_len()?.to_le_bytes().to_vec();
                bytes.extend([0; 4]);
                Ok(Progress::done(bytes))
            }
            code::QUERY_HANDLES => {
                let len = input.width.slot(0, 2) as usize;
                Ok(Progress::done(vec![0; len]))
            }
            code::GET_CONTEXT => Ok(Progress::done(socket.state.lock().context.clone())),
            code::SET_CONTEXT => {
                socket.state.lock().context.clone_from(&call.input);
                Ok(Progress::done(Vec::new()))
            }
            code::GET_INFORMATION => socket.information(&input),
            code::SET_INFORMATION => socket.change_information(&input),
            code::EVENT_SELECT => socket.select_events(&input),
            code::ENUM_EVENTS => socket.take_events(Handle(call.raw_input)),
            code::OPTION => socket.option(&input, call.capacity),
            code::TRANSMIT_FILE => files::transmit(socket, &input, request),
            code::LIST_ADDRESSES => locals::list(&input),
            code::QUERY_ROUTE => locals::route(&input),
            code::AWAIT_ADDRESS_CHANGE | code::AWAIT_ROUTE_CHANGE => {
                socket.await_news(&input, request)
            }
            code::NO_OPERATION => Ok(Progress::done(Vec::new())),
            code => {
                tracing::debug!(code = format_args!("{code:#x}"), "unknown socket call");
                Err(NtStatus::INVALID_DEVICE_REQUEST)
            }
        }
    }

    fn close(&self) {
        let socket = &self.0;
        let polls: Vec<_> = {
            let mut state = socket.state.lock();
            state.selection = Selection::default();
            std::mem::take(&mut state.polls)
        };
        for poll in polls.iter().filter_map(Weak::upgrade) {
            poll.close(socket);
        }
        if let Ok(reactor) = reactor::current() {
            reactor.forget(socket);
        }
        if let Ok(file) = socket.raw() {
            unsafe { libc::shutdown(file, libc::SHUT_RD) };
        }
    }
}

impl Shared {
    fn plain(&self, request: &Request, flags: i32) -> Transfer {
        Transfer {
            flags,
            ..Transfer::plain(vec![(request.buffer(), request.capacity())])
        }
    }
}

impl Device for Helper {
    fn control(&self, call: Control, request: &Arc<Request>) -> Result<Progress, NtStatus> {
        match call.code {
            code::POLL => start_poll(&Reader::new(&call.input), request),
            code::CONNECT => {
                let connect = Connect::read(&Reader::new(&call.input))?;
                let object = Process::current().handles.get(connect.socket)?;
                socket_behind(&object)?.connect(&connect.address, None, request)
            }
            _ => Err(NtStatus::INVALID_DEVICE_REQUEST),
        }
    }
}

fn end_after(ticks: i64) -> Option<Instant> {
    const NANOSECONDS_PER_TICK: u64 = 100;
    let left = match ticks {
        i64::MIN | i64::MAX => return None,
        ..0 => ticks.unsigned_abs(),
        _ => ticks
            .saturating_sub(crate::shared_data::system_time())
            .max(0) as u64,
    };
    let left = Duration::from_nanos(left.saturating_mul(NANOSECONDS_PER_TICK));
    Instant::now().checked_add(left)
}

fn start_poll(input: &Reader, request: &Arc<Request>) -> Result<Progress, NtStatus> {
    const ENTRIES_AT: usize = 16;
    static NEXT: AtomicU64 = AtomicU64::new(1);
    let count = input.half(8)? as usize;
    let handles = &Process::current().handles;
    let mut fields = input.fields_from(ENTRIES_AT);
    let entries = (0..count)
        .map(|_| {
            let (handle, wanted, _status) = (fields.handle()?, fields.half()?, fields.half()?);
            let object = handles.get(handle)?;
            Ok((handle.0, wanted, object))
        })
        .collect::<Result<Vec<_>, NtStatus>>()?;
    let limit = input.bytes(0)?;
    let ticks = i64::from_le_bytes(limit);
    let poll = Arc::new(Poll {
        number: NEXT.fetch_add(1, Ordering::Relaxed),
        end: end_after(ticks),
        request: request.clone(),
        entries,
        limit,
        width: input.width,
    });
    let ready = poll.ready();
    if !ready.is_empty() || ticks == 0 {
        return Ok(Progress::done(poll.answer(&ready)));
    }
    request.defer();
    request.keep(poll.clone());
    for (_, _, object) in &poll.entries {
        if let Ok(socket) = socket_behind(object) {
            let mut state = socket.state.lock();
            state.waiting_polls();
            state.polls.push(Arc::downgrade(&poll));
            drop(state);
            socket.watch_for(request);
        }
    }
    if let Some(end) = poll.end {
        reactor::current()?.end_at(end, &poll);
    }
    poll.check();
    Ok(Progress::Pending)
}

impl Poll {
    fn ready(&self) -> Vec<(u64, u32, NtStatus)> {
        self.entries
            .iter()
            .filter_map(|(handle, wanted, object)| {
                let (events, status) = socket_behind(object).ok()?.ready(*wanted);
                (events != 0).then_some((*handle, events, status))
            })
            .collect()
    }

    fn answer(&self, ready: &[(u64, u32, NtStatus)]) -> Vec<u8> {
        let mut bytes = self.limit.to_vec();
        bytes.extend((ready.len() as u32).to_le_bytes());
        bytes.extend([0; 4]);
        for (handle, events, status) in ready {
            self.width.append(&mut bytes, *handle);
            bytes.extend(events.to_le_bytes());
            bytes.extend(status.0.to_le_bytes());
        }
        bytes
    }

    fn check(&self) {
        let ready = self.ready();
        if !ready.is_empty() && self.request.claim() {
            self.request
                .complete(NtStatus::SUCCESS, &self.answer(&ready));
        }
    }

    fn end(&self) {
        if self.request.claim() {
            self.request.complete(NtStatus::TIMEOUT, &self.answer(&[]));
        }
    }

    fn close(&self, socket: &Socket) {
        let closed: Vec<_> = self
            .entries
            .iter()
            .filter(|(_, _, object)| {
                socket_behind(object).is_ok_and(|known| known.number == socket.number)
            })
            .map(|(handle, _, _)| (*handle, event::LOCAL_CLOSE, NtStatus::SUCCESS))
            .collect();
        if self.request.claim() {
            self.request
                .complete(NtStatus::SUCCESS, &self.answer(&closed));
        }
    }
}

impl Drop for Poll {
    fn drop(&mut self) {
        if let Some(end) = self.end
            && let Ok(reactor) = reactor::current()
        {
            reactor.forget_poll(end, self.number);
        }
    }
}
