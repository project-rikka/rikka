use crate::bytes::{half, word};
use std::sync::Arc;

use rikka_nt_abi::{Handle, NtStatus, Plain, UnicodeString};
use rikka_nt_etl::{CLASSIC_HEAD_LEN, Enabled, Event, Extra, HEAD_LEN, Wish, Writer};

use super::arguments::{DONE, Reply};
use crate::counter;
use crate::cpu::User;
use crate::event_tracing::{
    Clock, Collector, Connection, ENDPOINT_TRIGGERS, MOST_SESSIONS, PACKET_LEN, Place,
    Registration, Request, Settings, Statistics, narration,
};
use crate::files::{Location, locate};
use crate::objects::{Foreign, Name, Object, read_text};
use crate::process::Process;
use crate::security::unique_id;
use crate::session::Session;
use crate::shared_data::system_time;
use crate::text::from_utf16_bytes;
use crate::thread::current_thread_id;

const NO_SUCH_SESSION: NtStatus = NtStatus(0xc000_0296);
const NO_SUCH_PROVIDER: NtStatus = NtStatus(0xc000_0295);

mod operation {
    pub(super) const START_SESSION: u32 = 1;
    pub(super) const STOP_SESSION: u32 = 2;
    pub(super) const UPDATE_SESSION: u32 = 4;
    pub(super) const FLUSH_SESSION: u32 = 5;
    pub(super) const CONNECT_READER: u32 = 11;
    pub(super) const CREATE_ACTIVITY: u32 = 12;
    pub(super) const DISCONNECT_READER: u32 = 14;
    pub(super) const REGISTER_PROVIDER: u32 = 0xf;
    pub(super) const RECEIVE_NOTIFICATION: u32 = 0x10;
    pub(super) const SEND_NOTIFICATION: u32 = 0x11;
    pub(super) const REPLY_TO_NOTIFICATION: u32 = 0x12;
    pub(super) const LIST_PROVIDERS: u32 = 0x15;
    pub(super) const DESCRIBE_PROVIDER: u32 = 0x16;
    pub(super) const REGISTER_SECURITY_PROVIDER: u32 = 0x18;
    pub(super) const TELL_REFERENCE_TIME: u32 = 0x19;
    pub(super) const TRACK_BINARY: u32 = 0x1a;
    pub(super) const REGISTER_NOTIFICATIONS: u32 = 0x1b;
    pub(super) const SET_TRAITS: u32 = 0x1e;
    pub(super) const USE_DESCRIPTOR_TYPE: u32 = 0x1f;
    pub(super) const COUNT_SESSIONS: u32 = 0x2a;
    pub(super) const COUNT_PROCESSORS: u32 = 0x2c;
    pub(super) const SET_PROVIDER: u32 = 0x2f;
}

#[derive(Clone, Copy)]
struct Exchange {
    from: User<u8>,
    from_len: usize,
    to: User<u8>,
    to_len: usize,
    returned: User<u32>,
}

impl Exchange {
    fn read<const LEN: usize>(&self) -> Result<[u8; LEN], NtStatus> {
        if self.from_len < LEN {
            return Err(NtStatus::INVALID_PARAMETER);
        }
        self.from.cast().read()
    }

    fn answer(&self, bytes: &[u8]) -> Reply {
        if let Some(returned) = self.returned.given() {
            returned.write(bytes.len() as u32)?;
        }
        if self.to_len < bytes.len() {
            return Err(NtStatus::BUFFER_TOO_SMALL);
        }
        self.to.write_all(bytes)?;
        DONE
    }
}

fn register(exchange: Exchange) -> Reply {
    const INDEX_AT: usize = 0x14;
    const HANDLE_AT: usize = 0x18;
    const PACKET_AT: usize = 0x28;
    const ACCESS: u32 = 0x804;
    let mut answer = exchange.read::<PACKET_AT>()?.to_vec();
    let provider = *answer.first_chunk().ok_or(NtStatus::INVALID_PARAMETER)?;
    let index = half(&answer, INDEX_AT) & u32::from(u16::MAX);
    let providers = &Session::current().tracing.providers;
    let (registration, packet) = providers.register(provider, index);
    let registration = Arc::new(Object::Foreign(Foreign {
        kind: "EtwRegistration",
        data: Arc::new(registration),
    }));
    let handles = &Process::current().handles;
    let handle = handles.insert(registration, ACCESS, false);
    answer[HANDLE_AT..HANDLE_AT + 8].copy_from_slice(&handle.0.to_le_bytes());
    answer.extend(packet);
    let answered = exchange.answer(&answer);
    if answered.is_err() {
        handles.close(handle)?;
    }
    answered
}

mod session_field {
    pub(super) const HANDLE: usize = 0x08;
    pub(super) const IDENTIFIER: usize = 0x18;
    pub(super) const CLOCK: usize = 0x28;
    pub(super) const SETTINGS: usize = 0x30;
    pub(super) const STATISTICS: usize = 0x60;
    pub(super) const FILE: usize = 0x80;
    pub(super) const NAME: usize = 0x90;
    pub(super) const END: usize = 0xb0;
}

fn start_session(from: User<u8>) -> Result<Arc<Collector>, NtStatus> {
    let file = read_text(from.byte_offset(session_field::FILE).cast())?;
    let file = match file.trim_end_matches('\0') {
        "" => None,
        path => Some(host_path(path)?),
    };
    let name = read_text(from.byte_offset(session_field::NAME).cast())?;
    let clock = from.byte_offset(session_field::CLOCK).cast().read()?;
    let settings: Settings = from.byte_offset(session_field::SETTINGS).cast().read()?;
    let request = Request {
        name: name.trim_end_matches('\0').to_owned(),
        settings,
        identifier: from.byte_offset(session_field::IDENTIFIER).cast().read()?,
        clock: Clock::from_number(clock),
        file,
    };
    Session::current().tracing.collectors.start(request)
}

fn host_path(path: &str) -> Result<std::path::PathBuf, NtStatus> {
    let path = if path.starts_with('\\') {
        path.to_owned()
    } else {
        format!("\\??\\{path}")
    };
    let name = Name {
        root: None,
        path,
        attributes: 0,
    };
    match locate(&name)? {
        Location::Disk { path, .. } => Ok(path),
        _ => Err(NtStatus::INVALID_PARAMETER),
    }
}

fn change_session(function: u32, exchange: Exchange) -> Reply {
    if exchange.from_len.min(exchange.to_len) < session_field::END {
        return Err(NtStatus::INVALID_PARAMETER);
    }
    let from = exchange.from;
    let tracing = &Session::current().tracing;
    let collector = if function == operation::START_SESSION {
        start_session(from)?
    } else {
        let handle: u64 = from.byte_offset(session_field::HANDLE).cast().read()?;
        let found = match handle as u16 {
            0 => {
                let name = read_text(from.byte_offset(session_field::NAME).cast())?;
                tracing.collectors.named(name.trim_end_matches('\0'))
            }
            number => tracing.collectors.numbered(number),
        };
        found.ok_or(NO_SUCH_SESSION)?
    };
    match function {
        operation::STOP_SESSION => tracing.stop(&collector),
        operation::UPDATE_SESSION => {
            collector.update(from.byte_offset(session_field::SETTINGS).cast().read()?);
        }
        operation::FLUSH_SESSION => collector.flush(),
        _ => {}
    }
    describe_session(&collector, exchange)
}

fn describe_session(collector: &Collector, exchange: Exchange) -> Reply {
    let to = exchange.to;
    if to.address() != exchange.from.address() {
        to.write_all(&exchange.from.read_all(session_field::END)?)?;
    }
    let field = |at| to.byte_offset(at);
    field(session_field::HANDLE)
        .cast()
        .write(u64::from(collector.number))?;
    field(session_field::IDENTIFIER)
        .cast()
        .write(collector.identifier)?;
    field(session_field::CLOCK)
        .cast()
        .write(collector.clock.number())?;
    field(session_field::SETTINGS)
        .cast::<Settings>()
        .write(collector.settings())?;
    field(session_field::STATISTICS)
        .cast::<Statistics>()
        .write(collector.statistics())?;
    let file = collector.file.as_deref();
    let file = file.map(|path| Session::current().dos_path(path));
    write_text(field(session_field::FILE).cast(), &file.unwrap_or_default())?;
    write_text(field(session_field::NAME).cast(), &collector.name)?;
    if let Some(returned) = exchange.returned.given() {
        returned.write(session_field::END as u32)?;
    }
    DONE
}

fn write_text(at: User<UnicodeString>, text: &str) -> Result<(), NtStatus> {
    let mut string = at.read()?;
    let units: Vec<u16> = text.encode_utf16().chain([0]).collect();
    let len = size_of_val(&*units);
    if string.buffer == 0 || usize::from(string.maximum_length) < len {
        return Ok(());
    }
    User::new(string.buffer).write_all(&units)?;
    string.length = (len - size_of::<u16>()) as u16;
    at.write(string)
}

fn connect_reader(exchange: Exchange) -> Reply {
    const REQUEST_LEN: usize = 0x60;
    const CONNECTION_AT: usize = 0x48;
    const START_AT: usize = 0x50;
    const ACCESS: u32 = 1;
    let mut request = exchange.read::<REQUEST_LEN>()?;
    let collectors = &Session::current().tracing.collectors;
    let collector = collectors
        .numbered(half(&request, 0) as u16)
        .ok_or(NO_SUCH_SESSION)?;
    if !collector.is_read_as_it_comes() {
        return Err(NtStatus::INVALID_PARAMETER);
    }
    let handles = &Process::current().handles;
    let event = |at| handles.get(Handle(word(&request, at)));
    let place = Place {
        len: half(&request, 0x04) as usize,
        space: word(&request, 0x08),
        taken: word(&request, 0x10),
        list: word(&request, 0x28),
        count: word(&request, 0x30),
        lost: word(&request, 0x40),
    };
    let connection = Connection::open(collector, place, event(0x20)?, event(0x18)?)?;
    let reader = Arc::new(Object::Foreign(Foreign {
        kind: "EtwConsumer",
        data: Arc::new(connection),
    }));
    let connection = handles.insert(reader, ACCESS, false);
    request[CONNECTION_AT..START_AT].copy_from_slice(&connection.0.to_le_bytes());
    request[START_AT..].copy_from_slice(&reference_time());
    exchange.answer(&request)
}

fn reference_time() -> [u8; 16] {
    let [time, counter] = [system_time(), counter::value()].map(i64::to_le_bytes);
    let mut bytes = [0; 16];
    bytes[..8].copy_from_slice(&time);
    bytes[8..].copy_from_slice(&counter);
    bytes
}

fn send_notification(exchange: Exchange) -> Reply {
    const HEAD_LEN: usize = 0x48;
    const IS_ENABLING: u32 = 3;
    const PROVIDER_AT: usize = 0x28;
    const SESSION_AT: usize = 0x4e;
    let head = exchange.read::<HEAD_LEN>()?;
    if half(&head, 0) != IS_ENABLING {
        return exchange.answer(&head);
    }
    let packet = exchange.read::<PACKET_LEN>()?;
    let wish = packet[HEAD_LEN..].first_chunk::<{ Enabled::LEN }>();
    let wish = wish
        .and_then(Wish::read)
        .ok_or(NtStatus::INVALID_PARAMETER)?;
    let provider = packet[PROVIDER_AT..].first_chunk();
    let provider = *provider.ok_or(NtStatus::INVALID_PARAMETER)?;
    let session = half(&packet, SESSION_AT) as u16;
    let tracing = &Session::current().tracing;
    if tracing.collectors.numbered(session).is_none() {
        return Err(NO_SUCH_SESSION);
    }
    tracing.providers.tell_wish(provider, session, wish);
    exchange.answer(&head)
}

fn receive_notification(exchange: Exchange) -> Reply {
    let providers = &Session::current().tracing.providers;
    if exchange.to_len < PACKET_LEN {
        return exchange.answer(&[0; PACKET_LEN]);
    }
    let Some((packet, has_more)) = providers.next_notice() else {
        return Ok(NtStatus::NO_MORE_ENTRIES);
    };
    exchange.answer(&packet)?;
    Ok(if has_more {
        NtStatus::MORE_ENTRIES
    } else {
        NtStatus::SUCCESS
    })
}

pub(super) fn control(
    function: u32,
    from: User<u8>,
    from_len: u32,
    to: User<u8>,
    to_len: u32,
    returned: User<u32>,
) -> Reply {
    const IS_NARROW: u32 = 1 << 31;
    let exchange = Exchange {
        from,
        from_len: from_len as usize,
        to,
        to_len: to_len as usize,
        returned,
    };
    if let Some(returned) = returned.given() {
        returned.write(0)?;
    }
    let session = Session::current();
    match function & !IS_NARROW {
        function @ operation::START_SESSION..=operation::FLUSH_SESSION => {
            change_session(function, exchange)
        }
        operation::CREATE_ACTIVITY => {
            to.cast()
                .write([unique_id(), Process::current().id().into()])?;
            DONE
        }
        operation::CONNECT_READER => connect_reader(exchange),
        operation::DISCONNECT_READER => {
            let connection = Handle(u64::from_le_bytes(exchange.read()?));
            Process::current().handles.close(connection)?;
            DONE
        }
        operation::COUNT_PROCESSORS => exchange.answer(&1u32.to_le_bytes()),
        operation::COUNT_SESSIONS => exchange.answer(&u32::from(MOST_SESSIONS).to_le_bytes()),
        operation::TELL_REFERENCE_TIME => exchange.answer(&reference_time()),
        operation::REGISTER_PROVIDER => register(exchange),
        operation::SEND_NOTIFICATION => send_notification(exchange),
        operation::RECEIVE_NOTIFICATION => receive_notification(exchange),
        operation::REGISTER_NOTIFICATIONS => {
            let event = Handle(half(&exchange.read::<4>()?, 0).into());
            let event = Process::current().handles.get(event)?;
            session.tracing.providers.tell_through(event);
            DONE
        }
        operation::LIST_PROVIDERS => exchange.answer(&session.tracing.providers.list().concat()),
        operation::DESCRIBE_PROVIDER => {
            let described = session.tracing.providers.describe(exchange.read()?);
            exchange.answer(&described.ok_or(NO_SUCH_PROVIDER)?)
        }
        operation::REPLY_TO_NOTIFICATION
        | operation::REGISTER_SECURITY_PROVIDER
        | operation::TRACK_BINARY
        | operation::SET_TRAITS
        | operation::USE_DESCRIPTOR_TYPE
        | operation::SET_PROVIDER => DONE,
        function => {
            tracing::debug!(function, "unknown tracing control");
            Err(NtStatus::NOT_SUPPORTED)
        }
    }
}

#[repr(C)]
#[derive(Clone, Copy, Debug)]
pub(super) struct Written {
    head: [u8; HEAD_LEN],
    has_related: u8,
    padding: [u8; 3],
    count: u32,
    data: u64,
    related: [u8; 16],
}

unsafe impl Plain for Written {}

#[repr(C)]
#[derive(Clone, Copy, Debug)]
struct Piece {
    at: u64,
    len: u32,
    kind: u32,
}

unsafe impl Plain for Piece {}

fn writer() -> Writer {
    let process = Process::current();
    Writer {
        process: process.id(),
        thread: current_thread_id(),
        is_narrow: process.narrow.is_some(),
    }
}

mod kind {
    pub(super) const MASK: u32 = 0xff00;
    pub(super) const CLASSIC: u32 = 0x100;
    pub(super) const OF_PROVIDER: u32 = 0x300;
}

pub(super) fn event(handle: u64, flags: u32, len: u32, fields: User<u8>) -> Reply {
    match flags & kind::MASK {
        kind::OF_PROVIDER => write_event(Handle(handle), fields.cast().read()?),
        kind::CLASSIC => write_classic(handle as u16, len, fields),
        _ => DONE,
    }
}

fn write_event(handle: Handle, written: Written) -> Reply {
    const MOST_PIECES: u32 = 128;
    const LONGEST: usize = 0x1_0000;
    let provider = provider_of(handle)?;
    if written.count > MOST_PIECES {
        return Err(NtStatus::INVALID_PARAMETER);
    }
    let pieces = User::<Piece>::new(written.data).read_all(written.count as usize)?;
    if pieces.iter().map(|piece| piece.len as usize).sum::<usize>() >= LONGEST {
        return Err(NtStatus::BUFFER_OVERFLOW);
    }
    let pieces = pieces.into_iter().map(|piece| {
        let bytes = User::<u8>::new(piece.at).read_all(piece.len as usize)?;
        Ok((piece.kind, bytes))
    });
    let related = (written.has_related != 0).then_some(written.related);
    let pieces = pieces.collect::<Result<Vec<_>, NtStatus>>()?;
    record(provider, written.head, writer(), related, pieces)
}

fn provider_of(handle: Handle) -> Result<[u8; 16], NtStatus> {
    let registration = Process::current().handles.get(handle)?;
    let Object::Foreign(registration) = &*registration else {
        return Err(NtStatus::OBJECT_TYPE_MISMATCH);
    };
    let registration = registration.data.downcast_ref::<Registration>();
    Ok(registration.ok_or(NtStatus::OBJECT_TYPE_MISMATCH)?.provider)
}

pub(crate) struct DriverEvent {
    pub(crate) provider: Handle,
    pub(crate) process: u32,
    pub(crate) thread: u32,
    pub(crate) head: [u8; HEAD_LEN],
    pub(crate) related: Option<[u8; 16]>,
    pub(crate) pieces: Vec<(u32, Vec<u8>)>,
}

pub(crate) fn write_for_driver(event: DriverEvent) -> Reply {
    let writer = Writer {
        process: event.process,
        thread: event.thread,
        is_narrow: false,
    };
    let provider = provider_of(event.provider)?;
    record(provider, event.head, writer, event.related, event.pieces)
}

fn record(
    provider: [u8; 16],
    head: [u8; HEAD_LEN],
    writer: Writer,
    related: Option<[u8; 16]>,
    pieces: Vec<(u32, Vec<u8>)>,
) -> Reply {
    const DESCRIBES_EVENT: u32 = 1;
    const DESCRIBES_PROVIDER: u32 = 2;
    const NUMBER_AT: usize = 0x28;
    let mut data = Vec::new();
    let mut described = Vec::new();
    for (kind, bytes) in pieces {
        match kind {
            DESCRIBES_EVENT => described.push((Extra::Schema, bytes)),
            DESCRIBES_PROVIDER => described.push((Extra::Traits, bytes)),
            _ => {
                if provider == ENDPOINT_TRIGGERS && want_interface(&bytes) {
                    return DONE;
                }
                data.extend(bytes);
            }
        }
    }
    let related = related
        .as_ref()
        .map(|related| (Extra::RelatedActivity, related));
    let extras: Vec<(Extra, &[u8])> = related
        .into_iter()
        .map(|(kind, bytes)| (kind, bytes.as_slice()))
        .chain(described.iter().map(|(kind, bytes)| (*kind, &**bytes)))
        .collect();
    let described_as = |wanted: Extra| {
        let mut described = described.iter();
        let found = described.find(|(kind, _)| *kind == wanted);
        found.map_or(&[][..], |(_, bytes)| bytes)
    };
    narration::tell(
        &provider,
        half(&head, NUMBER_AT) as u16,
        described_as(Extra::Schema),
        described_as(Extra::Traits),
        &data,
    );
    let event =
        Event::new(head, provider, writer, &extras, &data).ok_or(NtStatus::BUFFER_OVERFLOW)?;
    Session::current().tracing.write(&event, provider);
    DONE
}

fn write_classic(session: u16, len: u32, fields: User<u8>) -> Reply {
    const FLAGS_AT: usize = 0x2c;
    const HAS_PIECES: u32 = 0x10_0000;
    let head: [u8; CLASSIC_HEAD_LEN] = fields.cast().read()?;
    let len = (len as usize)
        .checked_sub(CLASSIC_HEAD_LEN)
        .ok_or(NtStatus::INVALID_PARAMETER)?;
    let rest = fields.byte_offset(CLASSIC_HEAD_LEN);
    let data = if half(&head, FLAGS_AT) & HAS_PIECES == 0 {
        rest.read_all(len)?
    } else {
        let count = len / size_of::<Piece>();
        let mut data = Vec::new();
        for piece in rest.cast::<Piece>().read_all(count)? {
            data.extend(User::<u8>::new(piece.at).read_all(piece.len as usize)?);
        }
        data
    };
    let collectors = &Session::current().tracing.collectors;
    let collector = collectors
        .numbered(session)
        .ok_or(NtStatus::INVALID_HANDLE)?;
    let event = Event::classic(head, writer(), &data).ok_or(NtStatus::BUFFER_OVERFLOW)?;
    collector.write(&event);
    DONE
}

fn want_interface(text: &[u8]) -> bool {
    let text = from_utf16_bytes(text).unwrap_or_default();
    tracing::debug!(text, "endpoint wanted");
    let demands = &Session::current().demands;
    demands.raise(text.trim_end_matches('\0'))
}
