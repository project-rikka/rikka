use crate::bytes::{half, word};
use std::sync::Arc;
use std::sync::atomic::{AtomicU32, AtomicU64, Ordering};

use rikka_nt_abi::NtStatus;
use rikka_nt_shared::Mutex;

use super::{IoCompletion, Object, Packet, quotas};
use crate::process::Process;
use crate::states::StateName;

mod limit {
    pub(super) const PROCESS_TIME: u32 = 0x2;
    pub(super) const JOB_TIME: u32 = 0x4;
    pub(super) const ACTIVE_PROCESSES: u32 = 0x8;
    pub(super) const PROCESSORS: u32 = 0x10;
    pub(super) const PROCESS_MEMORY: u32 = 0x100;
    pub(super) const JOB_MEMORY: u32 = 0x200;
    pub(super) const BREAKAWAY_ALLOWED: u32 = 0x800;
    pub(super) const BREAKS_AWAY_SILENTLY: u32 = 0x1000;
    pub(super) const KILLS_ON_CLOSE: u32 = 0x2000;
}

mod message {
    pub(super) const JOB_TIME_USED_UP: u64 = 1;
    pub(super) const PROCESS_TIME_USED_UP: u64 = 2;
    pub(super) const TOO_MANY_PROCESSES: u64 = 3;
    pub(super) const NOBODY_LEFT: u64 = 4;
    pub(super) const PROCESS_CAME: u64 = 6;
    pub(super) const PROCESS_LEFT: u64 = 7;
    pub(super) const PROCESS_CRASHED: u64 = 8;
    pub(super) const PROCESS_MEMORY_REFUSED: u64 = 9;
    pub(super) const JOB_MEMORY_REFUSED: u64 = 10;
    pub(super) const MEMORY_NOTED: u64 = 11;
}

pub(crate) const LIMITS_LEN: usize = 0x98;
const PROCESS_TIME_AT: usize = 0x00;
const JOB_TIME_AT: usize = 0x08;
const FLAGS_AT: usize = 0x10;
const ACTIVE_LIMIT_AT: usize = 0x28;
const PROCESSORS_AT: usize = 0x30;
const PROCESS_MEMORY_AT: usize = 0x70;
const JOB_MEMORY_AT: usize = 0x78;
const PROCESS_PEAK_AT: usize = 0x80;
const JOB_PEAK_AT: usize = 0x88;

#[derive(Debug)]
struct State {
    processes: Vec<Arc<Process>>,
    total: u32,
    limits: [u8; LIMITS_LEN],
    restrictions: u32,
    completion: Option<(Arc<Object>, u64)>,
    told: AtomicU64,
    time_of_gone: u64,
    time_at_round: u64,
    peaks: Peaks,
    noted_memory: Option<u64>,
    transfer_attribution: u32,
    is_frozen: bool,
}

#[derive(Clone, Copy, Debug, Default)]
struct Peaks {
    process: u64,
    job: u64,
}

#[derive(Debug)]
pub(crate) struct Job {
    pub(crate) number: u32,
    pub(crate) wake_channel: StateName,
    state: Mutex<State>,
    handles: AtomicU32,
}

fn next_number() -> u32 {
    const COUNT_BITS: u32 = 16;
    static MADE: AtomicU32 = AtomicU32::new(1);
    let count = MADE.fetch_add(1, Ordering::Relaxed);
    rikka_nt_shared::process_id() << COUNT_BITS | count & ((1 << COUNT_BITS) - 1)
}

impl Default for Job {
    fn default() -> Self {
        const TEMPORARY: u32 = 3;
        const FOR_EVERYONE: u32 = 0;
        Self {
            number: next_number(),
            wake_channel: StateName::new(TEMPORARY, FOR_EVERYONE, false),
            state: Mutex::new(State {
                processes: Vec::new(),
                total: 0,
                limits: [0; LIMITS_LEN],
                restrictions: 0,
                completion: None,
                told: AtomicU64::new(0),
                time_of_gone: 0,
                time_at_round: 0,
                peaks: Peaks::default(),
                noted_memory: None,
                transfer_attribution: 0,
                is_frozen: false,
            }),
            handles: AtomicU32::new(0),
        }
    }
}

impl State {
    fn half(&self, at: usize) -> u32 {
        half(&self.limits, at)
    }

    fn word(&self, at: usize) -> u64 {
        word(&self.limits, at)
    }

    fn has(&self, limit: u32) -> bool {
        self.half(FLAGS_AT) & limit != 0
    }

    fn limit(&self, limit: u32, at: usize) -> Option<u64> {
        self.has(limit).then(|| self.word(at))
    }

    fn committed(&self) -> u64 {
        let committed = self.processes.iter().map(|known| known.memory.committed());
        committed.sum::<usize>() as u64
    }

    fn time_used(&self) -> u64 {
        let used = self.processes.iter().map(|known| quotas::time_used(known));
        used.sum::<u64>() + self.time_of_gone
    }

    fn tell(&self, message: u64, process: u32) {
        let Some((port, key)) = &self.completion else {
            return;
        };
        let packet = Packet {
            key: *key,
            context: process.into(),
            status: 0,
            information: message,
        };
        let posted = port
            .expect::<IoCompletion>()
            .and_then(|port| port.post(packet));
        match posted {
            Ok(()) => {
                self.told.fetch_add(1, Ordering::Relaxed);
            }
            Err(status) => tracing::warn!(%status, "failed to report to job"),
        }
    }
}

impl Job {
    pub(crate) fn assign(self: &Arc<Self>, process: &Arc<Process>) -> Result<(), NtStatus> {
        let mut state = self.state.lock();
        let limit = state.half(ACTIVE_LIMIT_AT) as usize;
        if state.half(FLAGS_AT) & limit::ACTIVE_PROCESSES != 0 && state.processes.len() >= limit {
            state.tell(message::TOO_MANY_PROCESSES, 0);
            return Err(NtStatus::QUOTA_EXCEEDED);
        }
        state.processes.push(process.clone());
        state.total += 1;
        state.tell(message::PROCESS_CAME, process.id());
        if state.is_frozen {
            process.suspend();
        }
        drop(state);
        process.join(self.clone());
        self.confine(process);
        Ok(())
    }

    fn confine(self: &Arc<Self>, process: &Arc<Process>) {
        let state = self.state.lock();
        let own = state.limit(limit::PROCESS_MEMORY, PROCESS_MEMORY_AT);
        let is_shared = state.has(limit::JOB_MEMORY) || state.noted_memory.is_some();
        process.commit_limits.narrow(own, is_shared);
        let processors = state.limit(limit::PROCESSORS, PROCESSORS_AT);
        let is_timed = state.has(limit::PROCESS_TIME | limit::JOB_TIME);
        drop(state);
        for thread in process.threads.all() {
            if let Some(processors) = processors
                && let Err(status) = thread.set_processors(processors)
            {
                tracing::warn!(%status, "failed to keep thread on processors of job");
            }
        }
        if is_timed {
            let job = self.clone();
            process.post(|_| quotas::guard_time(job));
        }
    }

    pub(super) fn refuses_memory(&self, process: &Process, wanted: u64, added: u64) -> bool {
        let mut state = self.state.lock();
        if state
            .limit(limit::PROCESS_MEMORY, PROCESS_MEMORY_AT)
            .is_some_and(|limit| wanted > limit)
        {
            state.tell(message::PROCESS_MEMORY_REFUSED, process.id());
            return true;
        }
        let of_all = state.committed() + added;
        if state
            .limit(limit::JOB_MEMORY, JOB_MEMORY_AT)
            .is_some_and(|limit| of_all > limit)
        {
            state.tell(message::JOB_MEMORY_REFUSED, process.id());
            return true;
        }
        let was_below = |noted: &u64| state.peaks.job <= *noted && of_all > *noted;
        if state.noted_memory.as_ref().is_some_and(was_below) {
            state.tell(message::MEMORY_NOTED, process.id());
        }
        state.peaks.process = state.peaks.process.max(wanted);
        state.peaks.job = state.peaks.job.max(of_all);
        false
    }

    pub(super) fn time_left(&self, process: &Process) -> Option<u64> {
        let state = self.state.lock();
        let own = state
            .limit(limit::PROCESS_TIME, PROCESS_TIME_AT)
            .map(|limit| limit.saturating_sub(quotas::time_used(process)));
        let shared = state.limit(limit::JOB_TIME, JOB_TIME_AT).map(|limit| {
            let used = state.time_used() - state.time_at_round;
            limit.saturating_sub(used)
        });
        let shared = shared.map(|left| match left {
            0 => 0,
            left => (left / state.processes.len().max(1) as u64).max(1),
        });
        own.into_iter().chain(shared).min()
    }

    pub(super) fn run_out_of_time(&self, process: &Process) {
        let state = self.state.lock();
        let is_own = state
            .limit(limit::PROCESS_TIME, PROCESS_TIME_AT)
            .is_some_and(|limit| limit <= quotas::time_used(process));
        let message = if is_own {
            message::PROCESS_TIME_USED_UP
        } else {
            message::JOB_TIME_USED_UP
        };
        state.tell(message, if is_own { process.id() } else { 0 });
        drop(state);
        if is_own {
            process.terminate(NtStatus::QUOTA_EXCEEDED);
        } else {
            self.terminate(NtStatus::QUOTA_EXCEEDED);
        }
    }

    pub(crate) fn transfer_attribution(&self) -> u32 {
        self.state.lock().transfer_attribution
    }

    pub(crate) fn attribute_transfers(&self, flags: u32) {
        self.state.lock().transfer_attribution = flags;
    }

    pub(crate) fn freeze(&self, is_frozen: bool) {
        let mut state = self.state.lock();
        if std::mem::replace(&mut state.is_frozen, is_frozen) == is_frozen {
            return;
        }
        for process in &state.processes {
            if is_frozen {
                process.suspend();
            } else {
                process.resume();
            }
        }
    }

    pub(crate) fn note_memory(self: &Arc<Self>, limit: Option<u64>) {
        self.state.lock().noted_memory = limit;
        for process in self.processes() {
            self.confine(&process);
        }
    }

    pub(crate) fn leave(&self, process: &Process) {
        const FIRST_CRASH: u32 = 0xc000_0000;
        let mut state = self.state.lock();
        let before = state.processes.len();
        state.processes.retain(|known| known.id() != process.id());
        if state.processes.len() == before {
            return;
        }
        state.time_of_gone += quotas::time_used(process);
        let message = if process.exit_status() >= FIRST_CRASH {
            message::PROCESS_CRASHED
        } else {
            message::PROCESS_LEFT
        };
        state.tell(message, process.id());
        if state.processes.is_empty() {
            state.tell(message::NOBODY_LEFT, 0);
        }
    }

    pub(crate) fn takes_child(&self, breaks_away: bool) -> bool {
        let flags = self.state.lock().half(FLAGS_AT);
        flags & limit::BREAKS_AWAY_SILENTLY == 0
            && !(breaks_away && flags & limit::BREAKAWAY_ALLOWED != 0)
    }

    pub(crate) fn processes(&self) -> Vec<Arc<Process>> {
        self.state.lock().processes.clone()
    }

    pub(crate) fn total(&self) -> u32 {
        self.state.lock().total
    }

    pub(crate) fn memory(&self) -> [u64; 2] {
        let state = self.state.lock();
        let committed = state.committed();
        [committed, state.peaks.job.max(committed)]
    }

    pub(crate) fn limits(&self) -> [u8; LIMITS_LEN] {
        let state = self.state.lock();
        let committed = state.processes.iter().map(|known| known.memory.committed());
        let most = committed.max().unwrap_or(0) as u64;
        let process = state.peaks.process.max(most);
        let job = state.peaks.job.max(state.committed());
        let mut limits = state.limits;
        limits[PROCESS_PEAK_AT..][..8].copy_from_slice(&process.to_le_bytes());
        limits[JOB_PEAK_AT..][..8].copy_from_slice(&job.to_le_bytes());
        limits
    }

    pub(crate) fn set_limits(self: &Arc<Self>, limits: &[u8]) {
        let mut state = self.state.lock();
        state.limits[..limits.len()].copy_from_slice(limits);
        state.time_at_round = state.time_used();
        drop(state);
        for process in self.processes() {
            self.confine(&process);
        }
    }

    pub(crate) fn restrictions(&self) -> u32 {
        self.state.lock().restrictions
    }

    pub(crate) fn restrict(&self, restrictions: u32) {
        self.state.lock().restrictions = restrictions;
    }

    pub(crate) fn report_to(&self, port: Arc<Object>, key: u64) -> Result<(), NtStatus> {
        port.expect::<IoCompletion>()?;
        let mut state = self.state.lock();
        state.completion = Some((port, key));
        state.told = AtomicU64::new(0);
        for process in &state.processes {
            state.tell(message::PROCESS_CAME, process.id());
        }
        Ok(())
    }

    pub(crate) fn told(&self) -> u64 {
        self.state.lock().told.load(Ordering::Relaxed)
    }

    pub(crate) fn report_to_nobody(&self) {
        self.state.lock().completion = None;
    }

    pub(crate) fn terminate(&self, status: NtStatus) {
        for process in self.processes() {
            process.terminate(status);
        }
    }

    pub(crate) fn add_handle(&self) {
        self.handles.fetch_add(1, Ordering::AcqRel);
    }

    pub(crate) fn remove_handle(&self) {
        let is_last = self.handles.fetch_sub(1, Ordering::AcqRel) == 1;
        if is_last && self.state.lock().half(FLAGS_AT) & limit::KILLS_ON_CLOSE != 0 {
            self.terminate(NtStatus::SUCCESS);
        }
    }
}
