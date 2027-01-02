use std::ops::Range;
use std::sync::Arc;

use rikka_nt_abi::{Handle, NtStatus};
use rikka_nt_shared::Mutex;

use super::Control;
use crate::bytes::{half, word};
use crate::cpu::User;
use crate::io::Progress;
use crate::memory::{Placement, Protect};
use crate::objects::Object;
use crate::process::Process;
use crate::session::Session;

mod code {
    pub(super) const COPY_HANDLE: u32 = 0x39_0034;
    pub(super) const ALLOCATE: u32 = 0x39_004c;
    pub(super) const FREE: u32 = 0x39_0050;
    pub(super) const COPY: u32 = 0x39_0054;
    pub(super) const FREE_OWN: u32 = 0x39_0058;
    pub(super) const LEND: u32 = 0x39_005c;
    pub(super) const TAKE_BACK: u32 = 0x39_0060;
}

#[derive(Debug, Default)]
pub(crate) struct LentMemory(Mutex<Vec<Range<u64>>>);

impl LentMemory {
    fn lend(&self, start: u64, len: u64) -> Result<(), NtStatus> {
        let end = start.checked_add(len).ok_or(NtStatus::INVALID_PARAMETER)?;
        self.0.lock().push(start..end);
        Ok(())
    }

    fn take_back(&self, start: u64) -> Result<(), NtStatus> {
        let mut ranges = self.0.lock();
        let found = ranges.iter().rposition(|range| range.start == start);
        ranges.swap_remove(found.ok_or(NtStatus::NOT_FOUND)?);
        Ok(())
    }

    fn covers(&self, start: u64, len: u64) -> bool {
        let ranges = self.0.lock();
        let Some(end) = start.checked_add(len) else {
            return false;
        };
        ranges
            .iter()
            .any(|range| range.start <= start && end <= range.end)
    }
}

fn client(handle: u64) -> Result<Arc<Process>, NtStatus> {
    if !Session::current().secrets.is_authority(Process::current()) {
        return Err(NtStatus::ACCESS_DENIED);
    }
    let object = Process::current().handles.get(Handle(handle))?;
    match &*object {
        Object::Process(process) => Ok(process.clone()),
        _ => Err(NtStatus::OBJECT_TYPE_MISMATCH),
    }
}

fn allocate(call: &Control) -> Result<Progress, NtStatus> {
    let len = half(&call.input, 8) as usize;
    let range = client(word(&call.input, 0))?.within(move |process| {
        let memory = &process.memory;
        let range = memory.allocate(len, Placement::ANYWHERE, Protect::READ_WRITE)?;
        process.lent.lend(range.start as u64, range.len() as u64)?;
        Ok(range)
    })?;
    let address = range.start as u64;
    Ok(Progress::done(address.to_le_bytes().to_vec()))
}

fn free_within(process: &Process, address: u64) -> Result<(), NtStatus> {
    process.lent.take_back(address)?;
    process.memory.release(address as usize, 0).map(drop)
}

fn free(call: &Control) -> Result<Progress, NtStatus> {
    let address = word(&call.input, 8);
    client(word(&call.input, 0))?.within(move |process| free_within(process, address))?;
    Ok(Progress::done(Vec::new()))
}

fn copy(call: &Control) -> Result<Progress, NtStatus> {
    const TO_PROCESS: u32 = 1;
    let process = client(word(&call.input, 0))?;
    let [there, here] = [8, 0x10].map(|at| word(&call.input, at));
    let len = half(&call.input, 0x18);
    if !process.lent.covers(there, len.into()) {
        return Err(NtStatus::ACCESS_DENIED);
    }
    let here = User::<u8>::new(here);
    if half(&call.input, 0x1c) == TO_PROCESS {
        process.write_memory(there, &here.read_all(len as usize)?)?;
    } else {
        let mut bytes = vec![0; len as usize];
        process.read_memory(there, &mut bytes)?;
        here.write_all(&bytes)?;
    }
    Ok(Progress::done(Vec::new()))
}

fn copy_handle(call: &Control) -> Result<Progress, NtStatus> {
    let process = client(word(&call.input, 8))?;
    let own = &Process::current().handles;
    let handle = Handle(word(&call.input, 0));
    let (access, _) = own.grant(handle)?;
    let copy = process.handles.insert(own.get(handle)?, access, false);
    Ok(Progress::done(copy.0.to_le_bytes().to_vec()))
}

pub(super) fn control(call: &Control) -> Option<Result<Progress, NtStatus>> {
    let own = Process::current();
    let address = word(&call.input, 0);
    let done = |result: Result<(), NtStatus>| result.map(|()| Progress::done(Vec::new()));
    Some(match call.code {
        code::COPY_HANDLE => copy_handle(call),
        code::ALLOCATE => allocate(call),
        code::FREE => free(call),
        code::COPY => copy(call),
        code::FREE_OWN => done(free_within(own, address)),
        code::LEND => done(own.lent.lend(address, half(&call.input, 8).into())),
        code::TAKE_BACK => done(own.lent.take_back(address)),
        _ => return None,
    })
}
