use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use rikka_nt_abi::NtStatus;
use rikka_nt_protection::{Protection, Signer, Strength};
use rikka_nt_shared::{Condvar, Mutex};

use crate::logon::log_on;
use crate::objects::{Deadline, Event, Name};
use crate::process::Process;
use crate::session::{Session, run_part, run_program_for_person};
use crate::stations::LET_IN;
use crate::thread::current_thread_id;

#[derive(Debug)]
struct Part {
    program: &'static str,
    is_personal: bool,
    protection: Option<Protection>,
    names: &'static [&'static str],
}

const SERVICE_MANAGER: &str = "\\RPC Control\\ntsvcs";

const PARTS: [Part; 3] = [
    Part {
        program: "Windows\\System32\\services.exe",
        is_personal: false,
        protection: Some(Protection {
            strength: Strength::Light,
            signer: Signer::WindowsCore,
        }),
        names: &[
            "\\BaseNamedObjects\\SvcctrlStartEvent_A3752DX",
            "\\PIPE\\ntsvcs",
            SERVICE_MANAGER,
            "\\RPC Control\\scerpc",
            "\\RPC Control\\epmapper",
        ],
    },
    Part {
        program: "Windows\\System32\\lsass.exe",
        is_personal: false,
        protection: None,
        names: &[
            "\\BaseNamedObjects\\LSA_RPC_SERVER_ACTIVE",
            "\\BaseNamedObjects\\LSA_SUBSYSTEM_INITIALIZED",
            "\\LsaAuthenticationPort",
            "\\PIPE\\lsass",
            "\\RPC Control\\LSARPC_ENDPOINT",
            "\\RPC Control\\LSA_EAS_ENDPOINT",
            "\\RPC Control\\LSA_IDPEXT_ENDPOINT",
            "\\RPC Control\\SidKey Local End Point",
            "\\SAM_SERVICE_STARTED",
            "\\RPC Control\\lsapolicylookup",
            "\\RPC Control\\lsasspirpc",
            "\\RPC Control\\protected_storage",
            "\\RPC Control\\samss lpc",
        ],
    },
    Part {
        program: "Windows\\System32\\ctfmon.exe",
        is_personal: true,
        protection: None,
        names: &[
            "\\Sessions\\1\\BaseNamedObjects\\CTF.AsmListCache.FMPDefault1",
            "\\Sessions\\1\\BaseNamedObjects\\MSCTF.Asm.MutexDefault1",
        ],
    },
];

const GATES: [Gate; 2] = [
    Gate {
        port: "\\RPC Control\\epmapper",
        opener: BASIC_SERVICES_RUN,
        is_open_to_system: false,
    },
    Gate {
        port: "\\RPC Control\\LSMApi",
        opener: LET_IN,
        is_open_to_system: true,
    },
];

#[derive(Debug)]
struct Gate {
    port: &'static str,
    opener: &'static str,
    is_open_to_system: bool,
}

const BASIC_SERVICES_RUN: &str = "\\BaseNamedObjects\\SC_AutoStartComplete";

const UNNEEDED: [&str; 1] = ["Windows\\System32\\Upfc.exe"];

const LIMIT: Duration = Duration::from_secs(20);

fn gate_of(name: &str) -> Option<&'static Gate> {
    GATES
        .iter()
        .find(|gate| gate.port.eq_ignore_ascii_case(name))
}

#[derive(Debug, Default)]
pub(crate) struct Parts {
    are_started: [AtomicBool; PARTS.len()],
    are_late: [AtomicBool; PARTS.len()],
    are_whole: [AtomicBool; PARTS.len()],
    made: Mutex<u64>,
    is_made: Condvar,
}

impl Parts {
    fn index_for(name: &str) -> Option<usize> {
        PARTS.iter().position(|part| {
            part.names
                .iter()
                .any(|known| known.eq_ignore_ascii_case(name))
        })
    }

    pub(crate) fn protection_of(program: &Path) -> Option<Protection> {
        let volume = &Session::current().volume;
        let mut parts = PARTS.iter();
        let part = parts.find(|part| volume.resolve(part.program) == program)?;
        part.protection
    }

    pub(crate) fn makes(name: &str) -> bool {
        let process = Process::current();
        if process.session() == 0 && gate_of(name).is_some() {
            return false;
        }
        Self::index_for(name).is_some_and(|index| {
            let program = Session::current().volume.resolve(PARTS[index].program);
            program != process.program.path()
        })
    }

    pub(crate) fn start_for(&self, name: &str) {
        let Some(index) = Self::index_for(name) else {
            return;
        };
        if !self.are_started[index].swap(true, Ordering::AcqRel) {
            let Part {
                program,
                is_personal,
                ..
            } = PARTS[index];
            tracing::debug!(program, name, "starting part of the system");
            let started = if is_personal {
                run_program_for_person(program)
            } else {
                run_part(Some(program), None)
            };
            if let Err(status) = started {
                tracing::error!(program, %status, "failed to start part of the system");
            }
        }
    }

    fn awaits(&self, index: usize) -> bool {
        let process = Process::current();
        let part = &PARTS[index];
        part.is_personal
            && process.session() != 0
            && !self.are_late[index].load(Ordering::Relaxed)
            && Session::current().volume.resolve(part.program) != process.program.path()
    }

    pub(crate) fn are_settled(&self) -> bool {
        PARTS
            .iter()
            .enumerate()
            .all(|(index, part)| !part.is_personal || self.are_whole[index].load(Ordering::Acquire))
    }

    pub(crate) fn hides(&self, name: &str, is_there: impl Fn(&str) -> bool) -> bool {
        let Some(index) = Self::index_for(name).filter(|index| self.awaits(*index)) else {
            return false;
        };
        let is_whole = &self.are_whole[index];
        if !is_whole.load(Ordering::Acquire) && PARTS[index].names.iter().all(|name| is_there(name))
        {
            is_whole.store(true, Ordering::Release);
        }
        !is_whole.load(Ordering::Acquire)
    }

    pub(crate) fn wait_for_personal<T>(
        &self,
        name: &str,
        find: impl Fn() -> Option<T>,
    ) -> Option<T> {
        let index = Self::index_for(name).filter(|index| self.awaits(*index))?;
        let found = self.wait_for(find);
        if found.is_none() {
            let program = PARTS[index].program;
            tracing::error!(program, name, "part of the system is late");
            self.are_late[index].store(true, Ordering::Relaxed);
        }
        found
    }

    pub(crate) fn contains_caller() -> bool {
        let process = Process::current();
        let volume = &Session::current().volume;
        let program = process.program.path();
        process.session() == 0
            && PARTS
                .iter()
                .any(|part| volume.resolve(part.program) == program)
    }

    pub(crate) fn does_without(program: &Path) -> bool {
        let volume = &Session::current().volume;
        Self::contains_caller()
            && UNNEEDED
                .iter()
                .any(|known| volume.resolve(known) == program)
    }

    pub(crate) fn note_started(&self, is_program: impl Fn(&str) -> bool) -> bool {
        let found = PARTS.iter().position(|part| is_program(part.program));
        if let Some(index) = found {
            self.are_started[index].store(true, Ordering::Release);
        }
        found.is_some()
    }

    pub(crate) fn wait_until_ready(&self, name: &str) -> Result<(), NtStatus> {
        if Self::index_for(name).is_some() && !name.eq_ignore_ascii_case(SERVICE_MANAGER) {
            let logon = &Session::current().logon;
            logon.ensure(|| run_part(None, Some(log_on)));
        }
        match gate_of(name) {
            Some(gate) if !gate.is_open_to_system || !Process::current().is_of_system() => {
                self.wait_for_signal(gate.opener)
            }
            _ => Ok(()),
        }
    }

    pub(crate) fn have_basic_services() -> bool {
        Self::has_signaled(BASIC_SERVICES_RUN, Deadline::PAST).is_ok()
    }

    pub(crate) fn wait_for_basic_services(&self) -> Result<(), NtStatus> {
        self.start_for(SERVICE_MANAGER);
        self.wait_for_signal(BASIC_SERVICES_RUN)
    }

    pub(crate) fn wait_for_signal(&self, event: &str) -> Result<(), NtStatus> {
        let session = Session::current();
        let name = Name::absolute(event);
        self.wait_for(|| session.namespace.open(&name).ok())
            .ok_or(NtStatus::TIMEOUT)?;
        Self::has_signaled(event, Deadline::after(LIMIT.as_nanos() as u64))
    }

    fn has_signaled(event: &str, deadline: Deadline) -> Result<(), NtStatus> {
        let session = Session::current();
        let event = session.namespace.open(&Name::absolute(event))?;
        let waited = event.expect::<Event>()?.waitable();
        match session
            .sync
            .wait(&[waited], false, deadline, current_thread_id())?
        {
            NtStatus::SUCCESS => Ok(()),
            status => Err(status),
        }
    }

    pub(crate) fn note_made(&self) {
        *self.made.lock() += 1;
        self.is_made.notify_all();
    }

    pub(crate) fn wait_for<T>(&self, find: impl Fn() -> Option<T>) -> Option<T> {
        let mut made = self.made.lock();
        loop {
            let seen = *made;
            drop(made);
            if let Some(found) = find() {
                return Some(found);
            }
            let (guard, waited) =
                self.is_made
                    .wait_timeout_while(self.made.lock(), LIMIT, |made| *made == seen);
            if waited.timed_out() {
                return None;
            }
            made = guard;
        }
    }
}
