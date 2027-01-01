use std::any::Any;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};

use rikka_nt_abi::{Handle, IoStatusBlock, NtStatus};
use rikka_nt_shared::{Mutex, OnceLock};
use rustix::thread::futex;

use crate::cpu::{User, blocked};
use crate::objects::{Event, IoCompletion, IoRing, Object, Packet, Waitable};
use crate::process::Process;
use crate::thread::{Apc, Thread};

const PENDING: u32 = 0;
const CLAIMED: u32 = 1;
const DONE: u32 = 2;
const TRIED: u32 = 3;
const RECALLED: u32 = 4;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum BlockForm {
    Wrapped,
    Own,
}

#[derive(Clone, Copy, Debug)]
pub(crate) struct Target {
    pub(crate) event: Handle,
    pub(crate) routine: u64,
    pub(crate) context: u64,
    pub(crate) block: User<IoStatusBlock>,
    pub(crate) form: BlockForm,
    pub(crate) to: u64,
    pub(crate) len: usize,
}

impl Target {
    pub(crate) fn is_heard_by_others(&self) -> bool {
        !self.event.is_null() || self.routine != 0
    }

    pub(crate) fn report_alone(
        &self,
        progress: &Progress,
        waits: bool,
    ) -> Result<NtStatus, NtStatus> {
        let (status, moved) = match progress {
            Progress::Moved(count) => (NtStatus::SUCCESS, *count),
            Progress::Partly(count) => (NtStatus::BUFFER_OVERFLOW, *count),
            _ => return Err(NtStatus::INVALID_DEVICE_REQUEST),
        };
        let process = Process::current();
        Report::of(self, process, waits).write(process, status, moved);
        Ok(status)
    }
}

#[derive(Clone, Copy, Debug)]
enum Report {
    Wide(User<IoStatusBlock>),
    Narrow(User<[u32; 2]>),
    InRing,
}

impl Report {
    fn of(target: &Target, process: &Process, waits: bool) -> Self {
        let block = target.block;
        if process.narrow.is_some() && target.form == BlockForm::Own {
            return Self::Narrow(User::new(block.address()));
        }
        let lasting = User::<u64>::new(block.address());
        match lasting.read() {
            Ok(address @ 1..=0xffff_ffff) if process.narrow.is_some() && !waits => {
                Self::Narrow(User::new(address))
            }
            _ => Self::Wide(block),
        }
    }

    fn address(self) -> u64 {
        match self {
            Self::Wide(block) => block.address(),
            Self::Narrow(block) => block.address(),
            Self::InRing => 0,
        }
    }

    fn write(self, process: &Process, status: NtStatus, information: usize) {
        let mut bytes = [0; size_of::<IoStatusBlock>()];
        bytes[..4].copy_from_slice(&status.0.to_le_bytes());
        let len = match self {
            Self::Wide(_) => {
                bytes[8..].copy_from_slice(&information.to_le_bytes());
                bytes.len()
            }
            Self::Narrow(_) => {
                bytes[4..8].copy_from_slice(&(information as u32).to_le_bytes());
                8
            }
            Self::InRing => return,
        };
        let _ = process.write_memory(self.address(), &bytes[..len]);
    }
}

#[derive(Debug)]
pub(crate) enum Progress {
    Done { status: NtStatus, bytes: Vec<u8> },
    Pending,
    Moved(usize),
    Partly(usize),
    Filled { bytes: Vec<u8>, count: usize },
}

impl Progress {
    pub(crate) fn done(bytes: Vec<u8>) -> Self {
        Self::Done {
            status: NtStatus::SUCCESS,
            bytes,
        }
    }
}

#[derive(Clone, Debug)]
pub(crate) struct RingEntry {
    pub(crate) ring: Arc<IoRing>,
    pub(crate) id: u64,
}

#[derive(Debug)]
pub(crate) struct Request {
    process: Arc<Process>,
    thread: Option<Arc<Thread>>,
    target: Target,
    report: Report,
    event: Option<Arc<Object>>,
    port: Option<Port>,
    ring: Option<RingEntry>,
    state: AtomicU32,
    status: AtomicU32,
    is_deferred: AtomicBool,
    completion: Arc<Completion>,
    kept: Mutex<Option<Kept>>,
    recall: Mutex<Option<Recall>>,
}

struct Recall(Box<dyn FnOnce() + Send>);

impl std::fmt::Debug for Recall {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.write_str("Recall")
    }
}

struct Kept(#[allow(dead_code)] Arc<dyn Any + Send + Sync>);

impl std::fmt::Debug for Kept {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.write_str("Kept")
    }
}

#[derive(Clone, Debug)]
pub(crate) struct Port {
    object: Arc<Object>,
    key: u64,
}

#[derive(Debug)]
pub(crate) struct Completion {
    port: OnceLock<Port>,
    is_idle: Event,
    pending: Mutex<Vec<Arc<Request>>>,
    modes: AtomicU32,
}

const SKIPS_PORT_ON_SUCCESS: u32 = 1;

impl Default for Completion {
    fn default() -> Self {
        Self {
            port: OnceLock::new(),
            is_idle: Event::new(true, true),
            pending: Mutex::default(),
            modes: AtomicU32::new(0),
        }
    }
}

impl Completion {
    pub(crate) fn report_to(&self, object: Arc<Object>, key: u64) -> Result<(), NtStatus> {
        object.expect::<IoCompletion>()?;
        let port = Port { object, key };
        self.port.set(port).map_err(|_| NtStatus::INVALID_PARAMETER)
    }

    pub(crate) fn has_port(&self) -> bool {
        self.port.get().is_some()
    }

    pub(crate) fn set_modes(&self, modes: u32) {
        self.modes.fetch_or(modes, Ordering::Relaxed);
    }

    pub(crate) fn modes(&self) -> u32 {
        self.modes.load(Ordering::Relaxed)
    }

    fn set_busy(&self, is_busy: bool) {
        let changed = if is_busy {
            self.is_idle.reset()
        } else {
            self.is_idle.set()
        };
        if let Err(status) = changed {
            tracing::error!(%status, "failed to signal file");
        }
    }

    pub(crate) fn waitable(&self) -> Waitable<'_> {
        self.is_idle.waitable()
    }

    pub(crate) fn cancel(&self, is_wanted: impl Fn(&Request) -> bool) -> bool {
        let wanted: Vec<_> = {
            let mut pending = self.pending.lock();
            pending.retain(|request| request.state.load(Ordering::Acquire) != DONE);
            pending
                .iter()
                .filter(|request| is_wanted(request))
                .cloned()
                .collect()
        };
        for request in &wanted {
            request.cancel();
        }
        !wanted.is_empty()
    }
}

impl Request {
    pub(crate) fn new(
        target: Target,
        completion: &Arc<Completion>,
        waits: bool,
    ) -> Result<Arc<Self>, NtStatus> {
        let process = Process::current_shared();
        let event = if target.event.is_null() {
            None
        } else {
            let event = process.handles.get(target.event)?;
            event.expect::<Event>()?.reset()?;
            Some(event)
        };
        let port = completion.port.get().cloned();
        Ok(Arc::new(Self {
            event,
            port: port.filter(|_| target.routine == 0),
            ..Self::unheard(
                target,
                completion,
                Report::of(&target, &process, waits),
                process,
            )
        }))
    }

    pub(crate) fn for_ring(
        target: Target,
        completion: &Arc<Completion>,
        entry: RingEntry,
    ) -> Arc<Self> {
        let process = Process::current_shared();
        Arc::new(Self {
            ring: Some(entry),
            ..Self::unheard(target, completion, Report::InRing, process)
        })
    }

    fn unheard(
        target: Target,
        completion: &Arc<Completion>,
        report: Report,
        process: Arc<Process>,
    ) -> Self {
        Self {
            thread: process.threads.current().ok(),
            process,
            target,
            report,
            event: None,
            port: None,
            ring: None,
            state: AtomicU32::new(PENDING),
            status: AtomicU32::new(0),
            is_deferred: AtomicBool::new(false),
            completion: completion.clone(),
            kept: Mutex::default(),
            recall: Mutex::default(),
        }
    }

    pub(crate) fn is_of_ring(&self, ring: &Arc<IoRing>, id: u64) -> bool {
        let entry = self.ring.as_ref();
        entry.is_some_and(|entry| entry.id == id && Arc::ptr_eq(&entry.ring, ring))
    }

    pub(crate) fn is_of_thread(&self, id: u32) -> bool {
        self.thread.as_ref().is_some_and(|thread| thread.id() == id)
    }

    pub(crate) fn ends_with_thread(&self, id: u32) -> bool {
        self.is_of_thread(id) && self.port.is_none() && self.ring.is_none()
    }

    pub(crate) fn is_of_process(&self, id: u32) -> bool {
        self.process.id() == id
    }

    pub(crate) fn capacity(&self) -> usize {
        self.target.len
    }

    pub(crate) fn block(&self) -> u64 {
        self.report.address()
    }

    pub(crate) fn process(&self) -> &Arc<Process> {
        &self.process
    }

    pub(crate) fn buffer(&self) -> u64 {
        self.target.to
    }

    pub(crate) fn claim(&self) -> bool {
        self.turn(PENDING, CLAIMED).is_ok()
    }

    fn turn(&self, from: u32, to: u32) -> Result<u32, u32> {
        self.state
            .compare_exchange(from, to, Ordering::AcqRel, Ordering::Acquire)
    }

    pub(crate) fn begin_try(&self) -> bool {
        self.turn(PENDING, TRIED).is_ok()
    }

    pub(crate) fn give_back(&self) -> bool {
        let is_wanted = self.turn(TRIED, PENDING).is_ok();
        if !is_wanted {
            self.complete(NtStatus::CANCELLED, &[]);
        }
        is_wanted
    }

    fn cancel(&self) {
        loop {
            match self.turn(PENDING, CLAIMED) {
                Ok(_) => return self.complete(NtStatus::CANCELLED, &[]),
                Err(TRIED) if self.turn(TRIED, RECALLED).is_err() => {}
                Err(TRIED) => {
                    if let Some(Recall(recall)) = self.recall.lock().take() {
                        recall();
                    }
                    return;
                }
                Err(_) => return,
            }
        }
    }

    pub(crate) fn is_pending(&self) -> bool {
        matches!(self.state.load(Ordering::Acquire), PENDING | TRIED)
    }

    pub(crate) fn complete(&self, status: NtStatus, bytes: &[u8]) {
        let len = bytes.len().min(self.target.len);
        self.complete_moved(status, bytes, len);
    }

    pub(crate) fn complete_moved(&self, status: NtStatus, bytes: &[u8], moved: usize) {
        let copied = &bytes[..bytes.len().min(self.target.len)];
        let mut status = status;
        if !copied.is_empty() && self.process.write_memory(self.target.to, copied).is_err() {
            status = NtStatus::ACCESS_VIOLATION;
        }
        self.report.write(&self.process, status, moved);
        self.status.store(status.0, Ordering::Release);
        self.state.store(DONE, Ordering::Release);
        let _ = futex::wake(&self.state, futex::Flags::empty(), u32::MAX >> 1);
        self.kept.lock().take();
        if self.is_deferred.load(Ordering::Acquire) {
            self.completion.set_busy(false);
            let mut pending = self.completion.pending.lock();
            pending.retain(|request| !std::ptr::eq(&raw const **request, self));
        }
        self.tell(status, moved);
    }

    fn tell(&self, status: NtStatus, information: usize) {
        tracing::trace!(
            %status,
            information,
            process = self.process.host_id(),
            context = format_args!("{:#x}", self.target.context),
            has_port = self.port.is_some(),
            "operation finished"
        );
        if let Some(RingEntry { ring, id }) = &self.ring {
            return ring.complete(*id, status, information as u64);
        }
        if let Some(event) = &self.event {
            let _ = event.expect::<Event>().and_then(Event::set);
        }
        if let Some(thread) = self.thread.as_ref().filter(|_| self.target.routine != 0) {
            let _ = thread.queue_apc(Apc::new(
                self.target.routine,
                [self.target.context, self.block(), 0],
            ));
        }
        let Some(port) = &self.port else {
            return;
        };
        let skips = self.completion.modes() & SKIPS_PORT_ON_SUCCESS != 0
            && !status.is_error()
            && !self.is_deferred.load(Ordering::Acquire);
        if self.target.context == 0 || skips {
            return;
        }
        let packet = Packet {
            key: port.key,
            context: self.target.context,
            status: status.0.into(),
            information: information as u64,
        };
        let posted = port
            .object
            .expect::<IoCompletion>()
            .and_then(|port| port.post(packet));
        if let Err(status) = posted {
            tracing::warn!(%status, "failed to report finished operation");
        }
    }

    pub(crate) fn finish(&self, done: Result<Progress, NtStatus>) {
        if self.claim() {
            self.conclude(done);
        }
    }

    pub(crate) fn conclude(&self, done: Result<Progress, NtStatus>) {
        match done {
            Ok(Progress::Done { status, bytes }) => self.complete(status, &bytes),
            Ok(Progress::Moved(count)) => self.complete_moved(NtStatus::SUCCESS, &[], count),
            Ok(Progress::Partly(count)) => {
                self.complete_moved(NtStatus::BUFFER_OVERFLOW, &[], count);
            }
            Ok(Progress::Filled { bytes, count }) => {
                self.complete_moved(NtStatus::SUCCESS, &bytes, count);
            }
            Ok(Progress::Pending) => {}
            Err(status) => self.complete(status, &[]),
        }
    }

    pub(crate) fn when_recalled(&self, recall: impl FnOnce() + Send + 'static) {
        let _shared = rikka_nt_shared::Private::leave();
        *self.recall.lock() = Some(Recall(Box::new(recall)));
        if self.state.load(Ordering::Acquire) == RECALLED
            && let Some(Recall(recall)) = self.recall.lock().take()
        {
            recall();
        }
    }

    pub(crate) fn keep(&self, kept: Arc<dyn Any + Send + Sync>) {
        *self.kept.lock() = Some(Kept(kept));
    }

    fn wait(&self) -> NtStatus {
        loop {
            let state = self.state.load(Ordering::Acquire);
            if state == DONE {
                return NtStatus(self.status.load(Ordering::Acquire));
            }
            let flags = futex::Flags::empty();
            let _ = blocked(|| futex::wait(&self.state, flags, state, None));
        }
    }

    pub(crate) fn proceed(&self, progress: Result<Progress, NtStatus>, waits: bool) {
        match progress {
            Ok(Progress::Pending) if waits => {
                self.wait();
            }
            Ok(Progress::Pending) => {}
            done => {
                self.claim();
                self.conclude(done);
            }
        }
    }

    pub(crate) fn settle(
        self: &Arc<Self>,
        progress: Result<Progress, NtStatus>,
        waits: bool,
    ) -> Result<NtStatus, NtStatus> {
        let (status, bytes, moved) = match progress? {
            Progress::Done { status, bytes } => {
                let len = bytes.len().min(self.target.len);
                (status, bytes, len)
            }
            Progress::Moved(count) => (NtStatus::SUCCESS, Vec::new(), count),
            Progress::Partly(count) => (NtStatus::BUFFER_OVERFLOW, Vec::new(), count),
            Progress::Filled { bytes, count } => (NtStatus::SUCCESS, bytes, count),
            Progress::Pending if waits => {
                let status = self.wait();
                return if status.is_success() {
                    Ok(status)
                } else {
                    Err(status)
                };
            }
            Progress::Pending => return Ok(NtStatus::PENDING),
        };
        self.claim();
        self.complete_moved(status, &bytes, moved);
        if status.is_success() {
            Ok(status)
        } else {
            Err(status)
        }
    }

    pub(crate) fn defer(self: &Arc<Self>) {
        let completion = &self.completion;
        self.is_deferred.store(true, Ordering::Release);
        completion.set_busy(true);
        let mut pending = completion.pending.lock();
        pending.retain(|request| request.state.load(Ordering::Acquire) != DONE);
        pending.push(self.clone());
    }
}
