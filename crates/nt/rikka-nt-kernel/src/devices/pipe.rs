use std::collections::{BTreeMap, VecDeque};
use std::sync::{Arc, Weak};

use rikka_nt_abi::NtStatus;
use rikka_nt_shared::{Condvar, Mutex};

use super::{Control, Device, Opening};
use crate::io::{Progress, Request};
use crate::objects::Object;
use crate::parts::Parts;
use crate::process::Process;
use crate::security::{IMPERSONATES, Token, TokenKind};
use crate::services::Fields;
use crate::session::Session;

const FILE_DEVICE_NAMED_PIPE: u32 = 0x11;

const MESSAGES: u32 = 1;
pub(crate) const DOES_NOT_WAIT: u32 = 1;

pub(crate) mod code {
    pub(super) const DISCONNECT: u32 = 0x11_0004;
    pub(super) const LISTEN: u32 = 0x11_0008;
    pub(crate) const PEEK: u32 = 0x11_400c;
    pub(super) const WAIT: u32 = 0x11_0018;
    pub(super) const IMPERSONATE: u32 = 0x11_001c;
    pub(super) const CLIENT_PROCESS: u32 = 0x11_0024;
    pub(super) const CLIENT_PROCESS_AGAIN: u32 = 0x11_0054;
    pub(super) const FLUSH: u32 = 0x11_8040;
    pub(super) const PIPE_ATTRIBUTE: u32 = 0x11_0028;
    pub(super) const CONNECTION_ATTRIBUTE: u32 = 0x11_0030;
    pub(super) const TRANSCEIVE: u32 = 0x11_c017;
}

pub(crate) mod class {
    pub(crate) const STANDARD: u32 = 5;
    pub(super) const NAME: u32 = 9;
    pub(crate) const MODES: u32 = 23;
    pub(crate) const LOCAL: u32 = 24;
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Phase {
    Disconnected,
    Listening,
    Connected,
    Closing,
}

impl Phase {
    fn number(self) -> u32 {
        match self {
            Self::Disconnected => 1,
            Self::Listening => 2,
            Self::Connected => 3,
            Self::Closing => 4,
        }
    }

    fn failure(self) -> NtStatus {
        match self {
            Self::Disconnected => NtStatus::PIPE_DISCONNECTED,
            Self::Listening => NtStatus::PIPE_LISTENING,
            Self::Connected | Self::Closing => NtStatus::PIPE_BROKEN,
        }
    }
}

#[derive(Debug)]
struct Message {
    bytes: Vec<u8>,
    read: usize,
    writer: Option<Arc<Request>>,
}

#[derive(Debug, Default)]
struct Queue {
    messages: VecDeque<Message>,
    readers: VecDeque<Arc<Request>>,
    quota: usize,
}

#[derive(Clone, Copy, Debug, Default)]
struct Modes {
    reads_messages: bool,
    does_not_wait: bool,
}

#[derive(Debug)]
struct State {
    phase: Phase,
    queues: [Queue; 2],
    modes: [Modes; 2],
    listeners: Vec<Arc<Request>>,
    is_server_open: bool,
    processes: [u32; 2],
    client: Option<Arc<Object>>,
}

#[derive(Debug)]
pub(crate) struct Settings {
    pub(crate) name: String,
    pub(crate) has_messages: bool,
    pub(crate) reads_messages: bool,
    pub(crate) does_not_wait: bool,
    pub(crate) directions: u32,
    pub(crate) instance_limit: u32,
    pub(crate) input_quota: usize,
    pub(crate) output_quota: usize,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Purpose {
    Connections,
    Name,
}

#[derive(Debug)]
struct Instance {
    settings: Arc<Settings>,
    state: Mutex<State>,
}

#[derive(Debug, Default)]
struct Name {
    instances: Vec<Weak<Instance>>,
}

#[derive(Debug, Default)]
pub(crate) struct Pipes {
    names: Mutex<BTreeMap<String, Name>>,
    changed: Condvar,
}

#[derive(Debug, Default)]
pub(crate) struct PipeFolder {
    path: String,
}

#[derive(Debug)]
struct End {
    instance: Arc<Instance>,
    side: usize,
}

const SERVER: usize = 0;
const CLIENT: usize = 1;

impl Queue {
    fn len(&self) -> usize {
        self.messages
            .iter()
            .map(|message| message.bytes.len() - message.read)
            .sum()
    }

    fn take(&mut self, capacity: usize, by_message: bool) -> (Vec<u8>, bool) {
        let mut taken = Vec::new();
        while let Some(message) = self.messages.front_mut() {
            let rest = &message.bytes[message.read..];
            let count = rest.len().min(capacity - taken.len());
            taken.extend_from_slice(&rest[..count]);
            message.read += count;
            if message.read < message.bytes.len() {
                return (taken, by_message);
            }
            if let Some(message) = self.messages.pop_front()
                && let Some(writer) = message.writer
                && writer.claim()
            {
                writer.complete_moved(NtStatus::SUCCESS, &[], message.bytes.len());
            }
            if by_message || taken.len() == capacity {
                break;
            }
        }
        (taken, false)
    }

    fn admit(&mut self) {
        let mut held = 0;
        for message in &mut self.messages {
            held += message.bytes.len() - message.read;
            if held > self.quota {
                break;
            }
            if let Some(writer) = message.writer.take()
                && writer.claim()
            {
                writer.complete_moved(NtStatus::SUCCESS, &[], message.bytes.len());
            }
        }
    }

    fn serve(&mut self, by_message: bool) {
        while !self.messages.is_empty()
            && let Some(reader) = self.readers.pop_front()
        {
            if !reader.claim() {
                continue;
            }
            let (bytes, has_more) = self.take(reader.capacity(), by_message);
            let status = if has_more {
                NtStatus::BUFFER_OVERFLOW
            } else {
                NtStatus::SUCCESS
            };
            reader.complete(status, &bytes);
        }
        self.admit();
    }

    fn fail(&mut self, status: NtStatus) {
        for request in self.readers.drain(..) {
            if request.claim() {
                request.complete(status, &[]);
            }
        }
        for message in &mut self.messages {
            if let Some(writer) = message.writer.take()
                && writer.claim()
            {
                writer.complete(status, &[]);
            }
        }
    }
}

impl Instance {
    fn new(settings: Arc<Settings>) -> Arc<Self> {
        let queue = |quota: usize| Queue {
            quota,
            ..Queue::default()
        };
        let modes = Modes {
            reads_messages: settings.reads_messages,
            does_not_wait: settings.does_not_wait,
        };
        Arc::new(Self {
            state: Mutex::new(State {
                phase: Phase::Listening,
                queues: [queue(settings.input_quota), queue(settings.output_quota)],
                modes: [modes, Modes::default()],
                listeners: Vec::new(),
                is_server_open: true,
                processes: [Process::current().id(), 0],
                client: None,
            }),
            settings,
        })
    }

    fn connect(self: &Arc<Self>) -> Option<End> {
        let mut state = self.state.lock();
        if state.phase != Phase::Listening || !state.is_server_open {
            return None;
        }
        state.phase = Phase::Connected;
        state.processes[CLIENT] = Process::current().id();
        state.client = Some(Process::current().acting_token());
        state.modes[CLIENT] = Modes::default();
        for listener in state.listeners.drain(..) {
            if listener.claim() {
                listener.complete(NtStatus::SUCCESS, &[]);
            }
        }
        Some(End {
            instance: self.clone(),
            side: CLIENT,
        })
    }
}

impl Pipes {
    fn instances(&self, name: &str) -> Vec<Arc<Instance>> {
        let names = self.names.lock();
        let found = names.get(name).map(|name| &name.instances);
        found
            .into_iter()
            .flatten()
            .filter_map(Weak::upgrade)
            .collect()
    }

    fn add(
        &self,
        name: &str,
        settings: Settings,
        may_create: bool,
        may_open: bool,
    ) -> Result<(Arc<Instance>, bool), NtStatus> {
        let mut names = self.names.lock();
        names.retain(|_, name| {
            name.instances
                .retain(|instance| instance.strong_count() > 0);
            !name.instances.is_empty()
        });
        let known = names.get_mut(name);
        if known.is_none() && !may_create {
            return Err(NtStatus::OBJECT_NAME_NOT_FOUND);
        }
        let Some(known) = known else {
            let instance = Instance::new(Arc::new(settings));
            let instances = vec![Arc::downgrade(&instance)];
            names.insert(name.to_owned(), Name { instances });
            drop(names);
            self.changed.notify_all();
            Session::current().parts.note_made();
            return Ok((instance, true));
        };
        if !may_open {
            return Err(NtStatus::ACCESS_DENIED);
        }
        let settings = known
            .instances
            .iter()
            .find_map(Weak::upgrade)
            .map(|instance| instance.settings.clone())
            .ok_or(NtStatus::INSTANCE_NOT_AVAILABLE)?;
        if known.instances.len() as u32 >= settings.instance_limit {
            return Err(NtStatus::INSTANCE_NOT_AVAILABLE);
        }
        let instance = Instance::new(settings);
        known.instances.push(Arc::downgrade(&instance));
        drop(names);
        self.changed.notify_all();
        Ok((instance, false))
    }
}

pub(crate) fn create(
    name: &str,
    settings: Settings,
    purpose: Purpose,
    may_create: bool,
    may_open: bool,
) -> Result<(Arc<dyn Device>, bool), NtStatus> {
    let (instance, is_new) = if name.is_empty() {
        (Instance::new(Arc::new(settings)), true)
    } else {
        let name = name.to_lowercase();
        let pipes = &Session::current().pipes;
        pipes.add(&name, settings, may_create, may_open)?
    };
    if purpose == Purpose::Name {
        instance.state.lock().phase = Phase::Disconnected;
    }
    let end = End {
        instance,
        side: SERVER,
    };
    Ok((Arc::new(end), is_new))
}

fn aliased(name: &str) -> &str {
    match name {
        "protected_storage" | "netlogon" | "lsarpc" | "samr" => "lsass",
        "svcctl" => "ntsvcs",
        name => name,
    }
}

fn wanted_instances(name: &str) -> Result<Vec<Arc<Instance>>, NtStatus> {
    let session = Session::current();
    let found = session.pipes.instances(name);
    if !found.is_empty() {
        return Ok(found);
    }
    let name = aliased(name);
    let find = || Some(session.pipes.instances(name)).filter(|found| !found.is_empty());
    let path = format!("\\PIPE\\{name}");
    find()
        .or_else(|| {
            if Parts::makes(&path) {
                session.parts.start_for(&path);
                session.parts.wait_for(find)
            } else {
                session.demands.meet(&path, find)
            }
        })
        .ok_or(NtStatus::OBJECT_NAME_NOT_FOUND)
}

pub(super) fn connect(name: &str) -> Result<Arc<dyn Device>, NtStatus> {
    let instances = wanted_instances(name)?;
    let end = instances.iter().find_map(Instance::connect);
    end.map(|end| Arc::new(end) as Arc<dyn Device>)
        .ok_or(NtStatus::PIPE_NOT_AVAILABLE)
}

fn wait_for_instance(input: &[u8]) -> Result<Progress, NtStatus> {
    const TICK: std::time::Duration = std::time::Duration::from_nanos(100);
    const DEFAULT_TICKS: u64 = 500_000;
    const NAME_AT: usize = 14;
    let invalid = NtStatus::INVALID_PARAMETER;
    let ticks = input.first_chunk().ok_or(invalid)?;
    let ticks = i64::from_le_bytes(*ticks);
    let has_ticks = input.get(12).is_some_and(|given| *given != 0);
    let len = input.get(8..12).and_then(|len| len.try_into().ok());
    let len = u32::from_le_bytes(len.ok_or(invalid)?) as usize;
    let name = input.get(NAME_AT..NAME_AT + len).ok_or(invalid)?;
    let name = crate::text::from_utf16_bytes(name)?.to_lowercase();
    let limit = if has_ticks {
        ticks.unsigned_abs()
    } else {
        DEFAULT_TICKS
    };
    let end = std::time::Instant::now() + TICK * limit.min(u32::MAX.into()) as u32;
    let pipes = &Session::current().pipes;
    loop {
        let instances = wanted_instances(&name)?;
        let is_listening = |instance: &Arc<Instance>| {
            let state = instance.state.lock();
            state.phase == Phase::Listening && state.is_server_open
        };
        if instances.iter().any(is_listening) {
            return Ok(Progress::done(Vec::new()));
        }
        drop(instances);
        let left = end.saturating_duration_since(std::time::Instant::now());
        if left.is_zero() {
            return Err(NtStatus::IO_TIMEOUT);
        }
        drop(pipes.changed.wait_timeout(pipes.names.lock(), left));
    }
}

impl PipeFolder {
    pub(crate) fn path_of(&self, name: &str) -> String {
        let name = name.trim_matches('\\');
        match self.path.as_str() {
            "" => name.to_owned(),
            folder if name.is_empty() => folder.to_owned(),
            folder => format!("{folder}\\{name}"),
        }
    }
}

impl Device for PipeFolder {
    fn kind(&self) -> u32 {
        FILE_DEVICE_NAMED_PIPE
    }

    fn control(&self, call: Control, _request: &Arc<Request>) -> Result<Progress, NtStatus> {
        match call.code {
            code::WAIT => wait_for_instance(&call.input),
            _ => Err(NtStatus::INVALID_DEVICE_REQUEST),
        }
    }

    fn open(&self, name: &str, opening: &Opening) -> Result<Arc<dyn Device>, NtStatus> {
        let path = self.path_of(name).to_lowercase();
        if name.is_empty() || opening.is_directory() {
            return Ok(Arc::new(Self { path }));
        }
        connect(&path)
    }
}

impl End {
    fn other(&self) -> usize {
        1 - self.side
    }

    fn receive(&self, request: &Arc<Request>) -> Result<Progress, NtStatus> {
        let mut state = self.instance.state.lock();
        let modes = state.modes[self.side];
        let phase = state.phase;
        let has_messages = self.instance.settings.has_messages;
        let queue = &mut state.queues[self.side];
        if queue.messages.is_empty() {
            if phase != Phase::Connected {
                return Err(phase.failure());
            }
            if modes.does_not_wait {
                return Err(NtStatus::PIPE_EMPTY);
            }
            request.defer();
            queue.readers.retain(|reader| reader.is_pending());
            queue.readers.push_back(request.clone());
            return Ok(Progress::Pending);
        }
        let by_message = has_messages && modes.reads_messages;
        let (bytes, has_more) = queue.take(request.capacity(), by_message);
        queue.admit();
        let status = if has_more {
            NtStatus::BUFFER_OVERFLOW
        } else {
            NtStatus::SUCCESS
        };
        Ok(Progress::Done { status, bytes })
    }

    fn send(&self, bytes: Vec<u8>, request: Option<&Arc<Request>>) -> Result<Progress, NtStatus> {
        let mut state = self.instance.state.lock();
        if state.phase != Phase::Connected {
            return Err(match state.phase {
                Phase::Closing => NtStatus::PIPE_CLOSING,
                phase => phase.failure(),
            });
        }
        let other = self.other();
        let has_messages = self.instance.settings.has_messages;
        let by_message = has_messages && state.modes[other].reads_messages;
        let waits = !state.modes[self.side].does_not_wait;
        let len = bytes.len();
        if len == 0 && !has_messages {
            return Ok(Progress::Moved(0));
        }
        let queue = &mut state.queues[other];
        let has_readers = queue.readers.iter().any(|reader| reader.is_pending());
        let has_room = queue.len() + len <= queue.quota || has_readers;
        if !has_room && !waits {
            return Ok(Progress::Moved(0));
        }
        let writer = request.filter(|_| !has_room).cloned();
        let is_pending = writer.is_some();
        if let Some(writer) = &writer {
            writer.defer();
        }
        queue.messages.push_back(Message {
            bytes,
            read: 0,
            writer,
        });
        queue.serve(by_message);
        Ok(if is_pending {
            Progress::Pending
        } else {
            Progress::Moved(len)
        })
    }

    fn listen(&self, request: &Arc<Request>) -> Result<Progress, NtStatus> {
        if self.side != SERVER {
            return Err(NtStatus::ILLEGAL_FUNCTION);
        }
        let mut state = self.instance.state.lock();
        match state.phase {
            Phase::Connected => return Err(NtStatus::PIPE_CONNECTED),
            Phase::Closing => return Err(NtStatus::PIPE_CLOSING),
            Phase::Disconnected | Phase::Listening => {}
        }
        state.phase = Phase::Listening;
        if state.modes[SERVER].does_not_wait {
            return Err(NtStatus::PIPE_LISTENING);
        }
        request.defer();
        state.listeners.retain(|listener| listener.is_pending());
        state.listeners.push(request.clone());
        drop(state);
        Session::current().pipes.changed.notify_all();
        Ok(Progress::Pending)
    }

    fn disconnect(&self) -> Result<Progress, NtStatus> {
        if self.side != SERVER {
            return Err(NtStatus::ILLEGAL_FUNCTION);
        }
        let mut state = self.instance.state.lock();
        if state.phase == Phase::Disconnected {
            return Err(NtStatus::PIPE_DISCONNECTED);
        }
        state.phase = Phase::Disconnected;
        for queue in &mut state.queues {
            queue.fail(NtStatus::PIPE_DISCONNECTED);
            queue.messages.clear();
        }
        Ok(Progress::done(Vec::new()))
    }

    fn peek(&self, capacity: usize) -> Result<Progress, NtStatus> {
        const HEADER_LEN: usize = 16;
        let state = self.instance.state.lock();
        let queue = &state.queues[self.side];
        if queue.messages.is_empty() && state.phase != Phase::Connected {
            return Err(state.phase.failure());
        }
        let has_messages = self.instance.settings.has_messages;
        let first = queue
            .messages
            .front()
            .map_or(0, |message| message.bytes.len() - message.read);
        let (count, message_len) = if has_messages {
            (queue.messages.len() as u32, first as u32)
        } else {
            (0, 0)
        };
        let mut bytes = Vec::new();
        for word in [state.phase.number(), queue.len() as u32, count, message_len] {
            bytes.extend(word.to_le_bytes());
        }
        let room = capacity.saturating_sub(HEADER_LEN);
        let limit = if has_messages { 1 } else { usize::MAX };
        let shown = queue
            .messages
            .iter()
            .take(limit)
            .flat_map(|message| &message.bytes[message.read..]);
        bytes.extend(shown.take(room));
        let is_cut = room < if has_messages { first } else { queue.len() };
        Ok(Progress::Done {
            status: if is_cut {
                NtStatus::BUFFER_OVERFLOW
            } else {
                NtStatus::SUCCESS
            },
            bytes,
        })
    }

    fn impersonate(&self) -> Result<Progress, NtStatus> {
        const CANNOT_IMPERSONATE: NtStatus = NtStatus(0xc000_010d);
        let client = self.instance.state.lock().client.clone();
        let client = client.ok_or(CANNOT_IMPERSONATE)?;
        let kind = TokenKind::Impersonation(IMPERSONATES);
        let token = client.expect::<Token>()?.duplicate(kind);
        let token = Arc::new(Object::Token(token));
        let thread = Process::current().threads.current()?;
        thread.impersonate(Some(token));
        Ok(Progress::done(Vec::new()))
    }

    fn client_process(&self) -> Result<Progress, NtStatus> {
        let client = self.instance.state.lock().processes[CLIENT];
        let session = Session::current()
            .process(client)
            .map_or(0, |process| process.session());
        let bytes = [session, client].map(|number| u64::from(number).to_le_bytes());
        Ok(Progress::done(bytes.concat()))
    }

    fn attribute(&self, name: &[u8]) -> Result<Progress, NtStatus> {
        let name = name.split(|byte| *byte == 0).next().unwrap_or_default();
        let processes = self.instance.state.lock().processes;
        let answer = match name {
            b"ClientProcessId" => processes[CLIENT],
            b"ServerProcessId" => processes[SERVER],
            b"ClientSessionId" | b"ServerSessionId" => 1,
            _ => return Err(NtStatus::NOT_FOUND),
        };
        Ok(Progress::done(answer.to_le_bytes().to_vec()))
    }
}

impl Device for End {
    fn kind(&self) -> u32 {
        FILE_DEVICE_NAMED_PIPE
    }

    fn read(&self, request: &Arc<Request>) -> Result<Progress, NtStatus> {
        self.receive(request)
    }

    fn write(&self, bytes: Vec<u8>, request: &Arc<Request>) -> Result<Progress, NtStatus> {
        self.send(bytes, Some(request))
    }

    fn control(&self, call: Control, request: &Arc<Request>) -> Result<Progress, NtStatus> {
        match call.code {
            code::LISTEN => self.listen(request),
            code::DISCONNECT => self.disconnect(),
            code::PEEK => self.peek(call.capacity),
            code::TRANSCEIVE => {
                self.send(call.input, None)?;
                self.receive(request)
            }
            code::IMPERSONATE => self.impersonate(),
            code::CLIENT_PROCESS | code::CLIENT_PROCESS_AGAIN => self.client_process(),
            code::FLUSH => Ok(Progress::done(Vec::new())),
            code::WAIT => wait_for_instance(&call.input),
            code::PIPE_ATTRIBUTE | code::CONNECTION_ATTRIBUTE => self.attribute(&call.input),
            code => {
                tracing::debug!(code = format_args!("{code:#x}"), "unknown pipe call");
                Err(NtStatus::INVALID_DEVICE_REQUEST)
            }
        }
    }

    fn query(&self, class: u32) -> Option<Fields> {
        let state = self.instance.state.lock();
        let settings = &self.instance.settings;
        let modes = state.modes[self.side];
        Some(match class {
            class::STANDARD => Fields::default()
                .word(settings.input_quota as u64)
                .word(state.queues[self.side].len() as u64)
                .half(1)
                .byte(1)
                .byte(0)
                .short(0),
            class::NAME => {
                let name = format!("\\{}", settings.name.trim_start_matches('\\'));
                let units: Vec<u16> = name.encode_utf16().collect();
                let fields = Fields::default().half(units.len() as u32 * 2);
                units.into_iter().fold(fields, Fields::short)
            }
            class::MODES => Fields::default()
                .half(modes.reads_messages.into())
                .half(modes.does_not_wait.into()),
            class::LOCAL => {
                let waiting = &state.queues[self.side];
                let sent = &state.queues[self.other()];
                Fields::default()
                    .half(settings.has_messages.into())
                    .half(settings.directions)
                    .half(settings.instance_limit)
                    .half(1)
                    .half(settings.input_quota as u32)
                    .half(waiting.len() as u32)
                    .half(settings.output_quota as u32)
                    .half(sent.quota.saturating_sub(sent.len()) as u32)
                    .half(state.phase.number())
                    .half(1 - self.side as u32)
            }
            _ => return None,
        })
    }

    fn set(&self, class: u32, bytes: &[u8]) -> Result<(), NtStatus> {
        if class != class::MODES {
            return Err(NtStatus::INVALID_INFO_CLASS);
        }
        let ([reads, waits], _) = bytes
            .as_chunks::<4>()
            .0
            .split_first_chunk()
            .ok_or(NtStatus::INFO_LENGTH_MISMATCH)?;
        let mut state = self.instance.state.lock();
        state.modes[self.side] = Modes {
            reads_messages: u32::from_le_bytes(*reads) == MESSAGES,
            does_not_wait: u32::from_le_bytes(*waits) == DOES_NOT_WAIT,
        };
        Ok(())
    }

    fn open(&self, name: &str, _opening: &Opening) -> Result<Arc<dyn Device>, NtStatus> {
        if !name.is_empty() || self.side != SERVER {
            return Err(NtStatus::OBJECT_NAME_NOT_FOUND);
        }
        let end = self.instance.connect();
        end.map(|end| Arc::new(end) as Arc<dyn Device>)
            .ok_or(NtStatus::PIPE_NOT_AVAILABLE)
    }

    fn close(&self) {
        let mut state = self.instance.state.lock();
        if self.side == SERVER {
            state.is_server_open = false;
        }
        for listener in state.listeners.drain(..) {
            if listener.claim() {
                listener.complete(NtStatus::PIPE_BROKEN, &[]);
            }
        }
        state.phase = match state.phase {
            Phase::Connected => Phase::Closing,
            Phase::Closing => Phase::Disconnected,
            phase => phase,
        };
        state.queues[self.side].fail(NtStatus::PIPE_BROKEN);
        state.queues[self.side].messages.clear();
        let other = self.other();
        let readers = std::mem::take(&mut state.queues[other].readers);
        for reader in readers {
            if reader.claim() {
                reader.complete(NtStatus::PIPE_BROKEN, &[]);
            }
        }
    }
}
