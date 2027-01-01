mod entry;
mod keeper;
mod remote;

use rikka_nt_abi::NtStatus;

use crate::objects::{Event, Name, Object};
use crate::session::{Session, run_beside_person, run_in_session};

pub(crate) const MANAGER_PORT: &str = "\\SmApiPort";

const SERVICE_READY: &str = "\\BaseNamedObjects\\TermSrvReadyEvent";

pub(crate) const LET_IN: &str = "\\KernelObjects\\PersonLetIn";

const SESSION_OF_SERVICES: u32 = 0;
const SESSION_OF_PERSON: u32 = 1;

const NUMBER_AT: usize = 0;
const STATUS_AT: usize = 4;
const SESSION_AT: usize = 8;
const LOGON_PROCESS_AT: usize = 0x110;
const SUBSYSTEM_PROCESS_AT: usize = 0x118;
const LEAST_MESSAGE_LEN: usize = SUBSYSTEM_PROCESS_AT + size_of::<u64>();

fn word_at(bytes: &[u8], at: usize) -> u32 {
    bytes
        .get(at..)
        .and_then(<[u8]>::first_chunk)
        .map_or(0, |word| u32::from_le_bytes(*word))
}

fn put(bytes: &mut [u8], at: usize, value: &[u8]) {
    bytes[at..at + value.len()].copy_from_slice(value);
}

pub(crate) fn expect_service() {
    let session = Session::current();
    let event = |path| {
        session
            .namespace
            .provide(path, Object::Event(Event::new(true, false)))
    };
    let prepared = event(LET_IN)
        .and_then(|()| event(SERVICE_READY))
        .and_then(|()| run_beside_person(entry::let_in));
    if let Err(status) = prepared {
        tracing::error!(%status, "failed to prepare for sessions");
    }
}

pub(crate) fn let_person_in() -> Result<(), NtStatus> {
    let session = Session::current();
    if session.namespace.open(&Name::absolute(LET_IN)).is_err() {
        session.demands.want_sessions();
    }
    session.parts.wait_for_signal(LET_IN)
}

pub(crate) fn answer(request: &[u8]) -> Vec<u8> {
    const START_SESSION: u32 = 5;
    const STOP_SESSION: u32 = 6;
    let mut message = request.to_vec();
    message.resize(request.len().max(LEAST_MESSAGE_LEN), 0);
    let status = match word_at(request, NUMBER_AT) {
        START_SESSION => start_session(&mut message),
        STOP_SESSION => Ok(()),
        number => {
            tracing::debug!(number, "unknown request to session manager");
            Err(NtStatus::NOT_IMPLEMENTED)
        }
    };
    let status = status.err().unwrap_or(NtStatus::SUCCESS);
    put(&mut message, STATUS_AT, &status.0.to_le_bytes());
    message
}

fn start_session(message: &mut [u8]) -> Result<(), NtStatus> {
    let session = word_at(message, SESSION_AT);
    tracing::debug!(session, "session wanted");
    if !matches!(session, SESSION_OF_SERVICES | SESSION_OF_PERSON) {
        return Err(NtStatus::NOT_SUPPORTED);
    }
    let process = run_in_session(session, keeper::keep)?.id().to_le_bytes();
    put(message, LOGON_PROCESS_AT, &process);
    put(message, SUBSYSTEM_PROCESS_AT, &process);
    Ok(())
}
