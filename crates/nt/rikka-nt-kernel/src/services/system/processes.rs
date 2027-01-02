use std::fs;
use std::sync::Arc;

use rikka_nt_abi::NtStatus;
use rikka_nt_abi::memory::PAGE_SIZE;

use super::processors::cycles_per_tick;
use crate::process::{NORMAL_PRIORITY, Process};
use crate::security::Token;
use crate::services::Fields;
use crate::session::Session;
use crate::thread::Thread;

const TICKS_PER_BEAT: u64 = 100_000;

#[derive(Clone, Copy, Debug, Default)]
pub(in crate::services) struct Counters {
    pub(in crate::services) user: u64,
    pub(in crate::services) kernel: u64,
    pub(in crate::services) faults: u32,
    pub(in crate::services) virtual_size: u64,
    pub(in crate::services) resident: u64,
    pub(in crate::services) resident_peak: u64,
    pub(in crate::services) private: u64,
    is_waiting: bool,
}

impl Counters {
    fn from_stat(path: &str) -> Self {
        let text = fs::read_to_string(path).unwrap_or_default();
        let rest = text.rsplit_once(") ").map_or("", |(_, rest)| rest);
        let fields = rest.split(' ').collect::<Vec<_>>();
        let number = |index: usize| {
            fields
                .get(index)
                .and_then(|field| field.parse::<u64>().ok())
                .unwrap_or_default()
        };
        Self {
            user: number(11) * TICKS_PER_BEAT,
            kernel: number(12) * TICKS_PER_BEAT,
            faults: (number(7) + number(9)) as u32,
            virtual_size: number(20),
            resident: number(21) * PAGE_SIZE as u64,
            is_waiting: fields.first() != Some(&"R"),
            ..Self::default()
        }
    }

    pub(in crate::services) fn of(process: &Process) -> Self {
        let folder = format!("/proc/{}", process.host_id());
        let mut counters = Self::from_stat(&format!("{folder}/stat"));
        let status = fs::read_to_string(format!("{folder}/status")).unwrap_or_default();
        let bytes = |name: &str| {
            status
                .lines()
                .find_map(|line| {
                    let rest = line.strip_prefix(name)?;
                    rest.split_whitespace().next()?.parse::<u64>().ok()
                })
                .unwrap_or_default()
                * 1024
        };
        counters.resident_peak = bytes("VmHWM:");
        counters.private = bytes("RssAnon:") + bytes("VmSwap:");
        counters
    }

    pub(in crate::services) fn of_thread(thread: &Thread) -> Self {
        let process = thread.client.process / 8;
        let host = thread.client.thread / 8;
        Self::from_stat(&format!("/proc/{process}/task/{host}/stat"))
    }

    pub(in crate::services) fn cycles(&self) -> u64 {
        (self.user + self.kernel) * cycles_per_tick()
    }

    pub(in crate::services) fn memory(&self, fields: Fields) -> Fields {
        fields
            .word(self.virtual_size)
            .word(self.virtual_size)
            .half(self.faults)
            .word(self.resident_peak)
            .word(self.resident)
            .word(0)
            .word(0)
            .word(0)
            .word(0)
            .word(self.private)
            .word(self.private)
            .word(self.private)
    }
}

#[derive(Clone, Copy, Debug, Default)]
pub(in crate::services) struct Transfers {
    reads: u64,
    writes: u64,
    read: u64,
    written: u64,
    read_from_disk: u64,
    written_to_disk: u64,
}

impl Transfers {
    pub(in crate::services) fn of<'p>(processes: impl IntoIterator<Item = &'p Process>) -> Self {
        processes.into_iter().fold(Self::default(), |sum, process| {
            let path = format!("/proc/{}/io", process.host_id());
            let text = fs::read_to_string(path).unwrap_or_default();
            let number = |name: &str| {
                text.lines()
                    .find_map(|line| line.strip_prefix(name)?.trim().parse::<u64>().ok())
                    .unwrap_or_default()
            };
            Self {
                reads: sum.reads + number("syscr:"),
                writes: sum.writes + number("syscw:"),
                read: sum.read + number("rchar:"),
                written: sum.written + number("wchar:"),
                read_from_disk: sum.read_from_disk + number("read_bytes:"),
                written_to_disk: sum.written_to_disk + number("write_bytes:"),
            }
        })
    }

    pub(in crate::services) fn put(self, fields: Fields) -> Fields {
        fields
            .word(self.reads)
            .word(self.writes)
            .word(0)
            .word(self.read)
            .word(self.written)
            .word(0)
    }

    pub(in crate::services) fn put_disk(self, fields: Fields) -> Fields {
        fields
            .word(self.read_from_disk)
            .word(self.written_to_disk)
            .word(0)
            .word(0)
            .word(0)
    }
}

fn thread(fields: Fields, thread: &Thread, base: i32) -> Fields {
    const RUNNING: u32 = 2;
    const WAITING: u32 = 5;
    const USER_REQUEST: u32 = 6;
    let counters = Counters::of_thread(thread);
    let priority = (base + thread.settings().priority).max(0);
    let state = if counters.is_waiting {
        WAITING
    } else {
        RUNNING
    };
    fields
        .word(counters.kernel)
        .word(counters.user)
        .word(thread.created as u64)
        .half(0)
        .word(thread.start_address())
        .word(thread.client.process)
        .word(thread.client.thread)
        .half(priority as u32)
        .half(priority as u32)
        .half(0)
        .half(state)
        .half(if counters.is_waiting { USER_REQUEST } else { 0 })
        .half(0)
}

struct List {
    bytes: Vec<u8>,
    last: usize,
}

impl List {
    fn push(&mut self, entry: Fields) {
        const ALIGNMENT: usize = 8;
        let at = self.bytes.len().next_multiple_of(ALIGNMENT);
        self.bytes.resize(at, 0);
        if at != 0 {
            let distance = ((at - self.last) as u32).to_le_bytes();
            self.bytes[self.last..self.last + 4].copy_from_slice(&distance);
        }
        self.last = at;
        self.bytes.extend(entry.into_bytes());
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Detail {
    Plain,
    Extended,
    Full,
}

const STAND_INS: [(u32, &str); 2] = [(0, ""), (4, "System")];

struct Entry<'a> {
    id: u32,
    parent: u32,
    session: u32,
    name: &'a str,
    process: Option<&'a Arc<Process>>,
}

impl Entry<'_> {
    fn describe(&self, at: u64, detail: Detail) -> Fields {
        const THREADS_AT: usize = 0x100;
        const EXTENSION_LEN: usize = 0x170;
        let counters = self.process.map(|process| Counters::of(process));
        let counters = counters.unwrap_or_default();
        let threads = self
            .process
            .map(|process| process.threads.all())
            .unwrap_or_default();
        let thread_len = if detail == Detail::Plain { 0x50 } else { 0x88 };
        let extension_at = THREADS_AT + threads.len() * thread_len;
        let name_at = extension_at + EXTENSION_LEN;
        let name_len = self.name.encode_utf16().count() * 2;
        let created = self.process.map_or(0, |process| process.created);
        let priority = self
            .process
            .map_or(NORMAL_PRIORITY, |process| process.settings.base_priority());
        let mut fields = Fields::default()
            .half(0)
            .half(threads.len() as u32)
            .word(counters.private)
            .half(0)
            .half(threads.len() as u32)
            .word(0)
            .word(created as u64)
            .word(counters.user)
            .word(counters.kernel)
            .short(name_len as u16)
            .short(name_len as u16 + 2)
            .word(if self.name.is_empty() {
                0
            } else {
                at + name_at as u64
            })
            .half(priority as u32)
            .word(self.id.into())
            .word(self.parent.into())
            .half(self.process.map_or(0, |process| process.handles.len()) as u32)
            .half(self.session)
            .word(self.id.into());
        fields = counters.memory(fields);
        fields = Transfers::of(self.process.map(|process| &**process)).put(fields);
        for known in &threads {
            fields = thread(fields, known, priority);
            if detail != Detail::Plain {
                let (base, limit) = known.stack_range();
                fields = fields
                    .word(base)
                    .word(limit)
                    .word(known.start_address())
                    .word(known.teb)
                    .word(0)
                    .word(0)
                    .word(0);
            }
        }
        let mut sid = Vec::new();
        if detail == Detail::Full {
            const SID_AT: usize = 0x34;
            if let Some(process) = self.process
                && let Ok(token) = process.token().expect::<Token>()
            {
                sid = token.user().to_bytes();
            }
            let sid_at = EXTENSION_LEN + name_len + 2;
            fields = fields.until(extension_at + SID_AT).half(if sid.is_empty() {
                0
            } else {
                sid_at as u32
            });
        }
        fields = fields.until(name_at);
        let units = self.name.encode_utf16().chain([0]);
        units.fold(fields, Fields::short).bytes(&sid)
    }
}

pub(super) fn list(to: u64, detail: Detail) -> Vec<u8> {
    let mut list = List {
        bytes: Vec::new(),
        last: 0,
    };
    let next = |list: &List| to + list.bytes.len().next_multiple_of(8) as u64;
    for (id, name) in STAND_INS {
        let entry = Entry {
            id,
            parent: 0,
            session: 0,
            name,
            process: None,
        };
        list.push(entry.describe(next(&list), detail));
    }
    for process in Session::current().processes() {
        let name = process.name();
        let entry = Entry {
            id: process.id(),
            parent: process.parent,
            session: process.session(),
            name: &name,
            process: Some(&process),
        };
        list.push(entry.describe(next(&list), detail));
    }
    list.bytes
}

pub(super) fn counts() -> Fields {
    let processes = Session::current().processes();
    let threads = processes.iter().map(|process| process.threads.all().len());
    let handles = processes.iter().map(|process| process.handles.len());
    Fields::default()
        .half((processes.len() + STAND_INS.len()) as u32)
        .half(threads.sum::<usize>() as u32)
        .half(handles.sum::<usize>() as u32)
}

pub(super) fn list_briefly(to: u64) -> Vec<u8> {
    const NAME_AT: u64 = 0x30;
    let mut list = List {
        bytes: Vec::new(),
        last: 0,
    };
    for process in Session::current().processes() {
        let at = to + list.bytes.len().next_multiple_of(8) as u64;
        let name = process.name();
        let len = name.encode_utf16().count() as u16 * 2;
        let fields = Fields::default()
            .half(0)
            .word(process.id().into())
            .word(process.parent.into())
            .word(process.id().into())
            .short(len)
            .short(len + 2)
            .word(at + NAME_AT);
        list.push(name.encode_utf16().chain([0]).fold(fields, Fields::short));
    }
    list.bytes
}

pub(super) fn handles(is_wide: bool) -> Fields {
    let mut count = 0u64;
    let mut entries = Fields::default();
    for process in Session::current().processes() {
        for (handle, object, access, is_inherited) in process.handles.list() {
            count += 1;
            let kind = object.kind_index();
            let address = Arc::as_ptr(&object) as u64;
            entries = if is_wide {
                entries
                    .word(address)
                    .word(process.id().into())
                    .word(handle.0)
                    .half(access)
                    .short(0)
                    .short(kind)
                    .half(if is_inherited { 2 } else { 0 })
                    .half(0)
            } else {
                entries
                    .short(process.id() as u16)
                    .short(0)
                    .byte(kind as u8)
                    .byte(if is_inherited { 2 } else { 0 })
                    .short(handle.0 as u16)
                    .word(address)
                    .half(access)
                    .half(0)
            };
        }
    }
    let header = if is_wide {
        Fields::default().word(count).word(0)
    } else {
        Fields::default().half(count as u32).half(0)
    };
    header.bytes(&entries.into_bytes())
}

pub(super) fn image_name(id: u32) -> Result<String, NtStatus> {
    let session = Session::current();
    let process = session.process(id).ok_or(NtStatus::INVALID_CID)?;
    Ok(session.device_path(process.program.path()))
}
