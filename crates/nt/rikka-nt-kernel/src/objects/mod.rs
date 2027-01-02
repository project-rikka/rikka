mod completion;
mod factory;
mod handles;
mod holding;
mod job;
mod keyed;
mod known_dlls;
mod names;
mod ntsync;
mod packets;
mod quotas;
mod ring;
mod section;
mod signal;
mod sync;
mod timer;

use std::any::Any;
use std::sync::Arc;

use rikka_nt_abi::NtStatus;

use crate::access::Mapping;
use crate::debugging::Debugger;
use crate::files::File;
use crate::ports::Port;
use crate::process::Process;
use crate::registry::OpenKey;
use crate::security::Token;
use crate::session::Session;
use crate::thread::Thread;

pub(crate) use completion::{IoCompletion, Packet};
pub(crate) use factory::{Assignment, WorkerFactory};
pub(crate) use handles::HandleTable;
pub(crate) use holding::{Held, Holding};
pub(crate) use job::{Job, LIMITS_LEN};
pub(crate) use keyed::{KeyedEvent, Side};
pub use names::read_text;
pub(crate) use names::{Directory, Name, Namespace, PARTITION, SESSION};
pub(crate) use packets::{Cancellation, WaitCompletionPacket, Watchers};
pub(crate) use quotas::{CommitLimits, may_commit};
pub(crate) use ring::{IoRing, RingBuffer, RingShape};
pub(crate) use section::{Backing, Section, SectionContents};
pub use sync::{Deadline, Event};
pub(crate) use sync::{Mutant, Semaphore, SyncDevice, Waitable};
pub(crate) use timer::{Caller, Timer};

pub(crate) const KIND_NAMES: [&str; 26] = [
    "Type",
    "Directory",
    "SymbolicLink",
    "Token",
    "Job",
    "Process",
    "Thread",
    "Event",
    "Mutant",
    "Semaphore",
    "Timer",
    "IRTimer",
    "Profile",
    "KeyedEvent",
    "WindowStation",
    "Desktop",
    "Composition",
    "TpWorkerFactory",
    "IoCompletion",
    "WaitCompletionPacket",
    "File",
    "Section",
    "Key",
    "ALPC Port",
    "DebugObject",
    "IoRing",
];

#[derive(Debug)]
pub(crate) struct Foreign {
    pub(crate) kind: &'static str,
    pub(crate) data: Arc<dyn Any + Send + Sync>,
}

#[derive(Debug)]
pub(crate) enum Object {
    Debugger(Arc<Debugger>),
    Directory(Directory),
    Event(Event),
    File(File),
    Foreign(Foreign),
    Holding(Holding),
    IoCompletion(IoCompletion),
    IoRing(Arc<IoRing>),
    Job(Arc<Job>),
    Key(OpenKey),
    KeyedEvent(KeyedEvent),
    Mutant(Mutant),
    Port(Arc<Port>),
    Process(Arc<Process>),
    Section(Section),
    Semaphore(Semaphore),
    SubsystemPort,
    SymbolicLink(String),
    Thread(Arc<Thread>),
    Timer(Arc<Timer>),
    Token(Token),
    WaitCompletionPacket(WaitCompletionPacket),
    WorkerFactory(Arc<WorkerFactory>),
}

pub(crate) trait Kind: Sized {
    fn get(object: &Object) -> Option<&Self>;
}

macro_rules! kinds {
    ($($kind:ident),* $(,)?) => {
        $(
            impl Kind for $kind {
                fn get(object: &Object) -> Option<&Self> {
                    match object {
                        Object::$kind(found) => Some(found),
                        _ => None,
                    }
                }
            }
        )*
    };
}

kinds!(
    Debugger,
    Directory,
    Event,
    File,
    Holding,
    IoCompletion,
    KeyedEvent,
    Mutant,
    Section,
    Semaphore,
    Token,
    WaitCompletionPacket,
    WorkerFactory,
);

impl Object {
    pub(crate) fn expect<K: Kind>(self: &Arc<Self>) -> Result<&K, NtStatus> {
        K::get(self).ok_or(NtStatus::OBJECT_TYPE_MISMATCH)
    }

    pub(crate) fn expect_port(&self) -> Result<&Arc<Port>, NtStatus> {
        match self {
            Self::Port(port) => Ok(port),
            _ => Err(NtStatus::OBJECT_TYPE_MISMATCH),
        }
    }

    pub(crate) fn expect_foreign<T: Any + Send + Sync>(&self) -> Result<Arc<T>, NtStatus> {
        let data = match self {
            Self::Foreign(foreign) => foreign.data.clone().downcast().ok(),
            _ => None,
        };
        data.ok_or(NtStatus::OBJECT_TYPE_MISMATCH)
    }

    pub(crate) fn link_target(&self) -> Option<&str> {
        match self {
            Self::SymbolicLink(targets) => targets.split('\0').next(),
            _ => None,
        }
    }

    pub(crate) fn name(self: &Arc<Self>) -> String {
        match &**self {
            Self::Directory(directory) => directory.path().to_owned(),
            Self::File(file) => file
                .disk()
                .map(|disk| Session::current().device_path(&disk.real_path()))
                .unwrap_or_default(),
            Self::Key(open) => open.key.path.clone(),
            _ => {
                let namespace = &Session::current().namespace;
                namespace.path_of(self).unwrap_or_default()
            }
        }
    }

    fn add_handle(&self) {
        match self {
            Self::Debugger(debugger) => debugger.add_handle(),
            Self::File(file) => file.add_handle(),
            Self::IoRing(ring) => ring.add_handle(),
            Self::Job(job) => job.add_handle(),
            Self::Port(port) => port.add_handle(),
            _ => {}
        }
    }

    pub(crate) fn remove_handle(&self) {
        match self {
            Self::Debugger(debugger) => debugger.remove_handle(),
            Self::File(file) => file.remove_handle(),
            Self::IoRing(ring) => ring.remove_handle(),
            Self::Job(job) => job.remove_handle(),
            Self::Port(port) => port.remove_handle(),
            _ => {}
        }
    }

    pub(crate) fn mapping(&self) -> Mapping {
        Mapping::new(match self {
            Self::File(_) => return Mapping::FILE,
            Self::Section(_) => return Section::MAPPING,
            Self::Directory(_) => [0x2_0003, 0x2_000c, 0x2_0003, 0xf_000f],
            Self::SymbolicLink(_) => [0x2_0001, 0x2_0000, 0x2_0001, 0xf_0001],
            Self::Token(_) => [0x2_001a, 0x2_01e0, 0x2_0005, 0xf_01ff],
            Self::Process(_) => [0x2_0410, 0x2_0bea, 0x12_1001, 0x1f_ffff],
            Self::Thread(_) => [0x2_0048, 0x2_0437, 0x12_1800, 0x1f_ffff],
            Self::Job(_) => [0x2_0004, 0x2_000b, 0x12_0000, 0x1f_003f],
            Self::Mutant(_) => [0x2_0001, 0x2_0000, 0x12_0000, 0x1f_0001],
            Self::Key(_) => [0x2_0019, 0x2_0006, 0x2_0019, 0xf_003f],
            Self::Port(_) | Self::SubsystemPort => [0x2_0001, 0x1_0001, 0, 0x1f_0001],
            Self::Debugger(_) => [0x2_0001, 0x2_0002, 0x12_0000, 0x1f_000f],
            Self::Event(_)
            | Self::Semaphore(_)
            | Self::Timer(_)
            | Self::IoCompletion(_)
            | Self::IoRing(_)
            | Self::KeyedEvent(_)
            | Self::Holding(_)
            | Self::Foreign(_)
            | Self::WaitCompletionPacket(_)
            | Self::WorkerFactory(_) => [0x2_0001, 0x2_0002, 0x12_0000, 0x1f_0003],
        })
    }

    pub(crate) fn kind_name(&self) -> &'static str {
        match self {
            Self::Debugger(_) => "DebugObject",
            Self::Directory(_) => "Directory",
            Self::Event(_) => "Event",
            Self::File(_) => "File",
            Self::Foreign(foreign) => foreign.kind,
            Self::Holding(holding) => holding.kind_name(),
            Self::IoCompletion(_) => "IoCompletion",
            Self::IoRing(_) => "IoRing",
            Self::Job(_) => "Job",
            Self::Key(_) => "Key",
            Self::KeyedEvent(_) => "KeyedEvent",
            Self::Mutant(_) => "Mutant",
            Self::Process(_) => "Process",
            Self::Section(_) => "Section",
            Self::Semaphore(_) => "Semaphore",
            Self::Port(_) | Self::SubsystemPort => "ALPC Port",
            Self::SymbolicLink(_) => "SymbolicLink",
            Self::Thread(_) => "Thread",
            Self::Timer(_) => "Timer",
            Self::Token(_) => "Token",
            Self::WaitCompletionPacket(_) => "WaitCompletionPacket",
            Self::WorkerFactory(_) => "TpWorkerFactory",
        }
    }

    pub(crate) fn kind_index(&self) -> u16 {
        const FIRST: u16 = 2;
        let name = self.kind_name();
        let known = KIND_NAMES.iter().position(|known| *known == name);
        known.map_or(0, |index| index as u16 + FIRST)
    }

    pub(crate) fn restore_after_wait(&self) -> Result<(), NtStatus> {
        match self {
            Self::IoCompletion(port) => port.put_back(),
            _ => Ok(()),
        }
    }

    pub(crate) fn waitable(&self) -> Result<Waitable<'_>, NtStatus> {
        match self {
            Self::Debugger(debugger) => Ok(debugger.waitable()),
            Self::Event(event) => Ok(event.waitable()),
            Self::File(file) => match file.device().and_then(|device| device.signal()) {
                Some(signal) => signal.waitable(),
                None => Ok(file.completion.waitable()),
            },
            Self::IoCompletion(port) => Ok(port.waitable()),
            Self::Mutant(mutant) => Ok(mutant.waitable()),
            Self::Port(port) => port.waitable(),
            Self::Process(process) => Ok(process.exited().waitable()),
            Self::Semaphore(semaphore) => Ok(semaphore.waitable()),
            Self::Thread(thread) => Ok(thread.exited.waitable()),
            Self::Timer(timer) => Ok(timer.waitable()),
            _ => Err(NtStatus::OBJECT_TYPE_MISMATCH),
        }
    }
}
