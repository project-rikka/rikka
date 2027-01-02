use std::sync::Arc;

use rikka_nt_abi::{Handle, NtStatus, ObjectAttributes};

use super::arguments::{DONE, Reply};
use super::fields::Fields;
use super::object::{process_for, process_of};
use super::process::NtStatusArgument;
use super::room;
use super::sync::{create, open};
use super::system::processes::{Counters, Transfers};
use crate::access::right;
use crate::cpu::User;
use crate::objects::{Job, LIMITS_LEN, Object};
use crate::process::Process;

mod class {
    pub(super) const ACCOUNTING: u32 = 1;
    pub(super) const BASIC_LIMITS: u32 = 2;
    pub(super) const PROCESSES: u32 = 3;
    pub(super) const RESTRICTIONS: u32 = 4;
    pub(super) const COMPLETION_PORT: u32 = 7;
    pub(super) const ACCOUNTING_AND_TRANSFERS: u32 = 8;
    pub(super) const EXTENDED_LIMITS: u32 = 9;
    pub(super) const GROUPS: u32 = 11;
    pub(super) const NOTED_LIMITS: u32 = 12;
    pub(super) const FREEZE: u32 = 18;
    pub(super) const RATE_CONTROL: u32 = 15;
    pub(super) const COMPLETIONS: u32 = 17;
    pub(super) const EXTENDED_ACCOUNTING: u32 = 19;
    pub(super) const WAKES: u32 = 20;
    pub(super) const MEMORY: u32 = 28;
    pub(super) const IDENTIFIER: u32 = 30;
    pub(super) const TRANSFER_ATTRIBUTION: u32 = 42;
}

const BASIC_LIMITS_LEN: usize = 0x40;
const EXTENDED_LIMITS_LEN: usize = 0x90;

pub(super) fn job_of(handle: Handle) -> Result<Arc<Job>, NtStatus> {
    if handle.is_null() {
        return Process::current()
            .jobs()
            .pop()
            .ok_or(NtStatus::ACCESS_DENIED);
    }
    match &*Process::current().handles.get(handle)? {
        Object::Job(job) => Ok(job.clone()),
        _ => Err(NtStatus::OBJECT_TYPE_MISMATCH),
    }
}

pub(super) fn create_job(
    handle: User<Handle>,
    access: u32,
    attributes: User<ObjectAttributes>,
) -> Reply {
    create(handle, access, attributes, |_| {
        Ok(Object::Job(Arc::default()))
    })
}

pub(super) fn open_job(
    handle: User<Handle>,
    access: u32,
    attributes: User<ObjectAttributes>,
) -> Reply {
    open(handle, access, attributes, |object| {
        matches!(object, Object::Job(_))
    })
}

pub(super) fn assign(job: Handle, process: Handle) -> Reply {
    const RIGHTS: u32 = right::PROCESS_SET_QUOTA | right::PROCESS_TERMINATE;
    job_of(job)?.assign(&process_for(process, RIGHTS)?)?;
    DONE
}

pub(super) fn terminate(job: Handle, status: NtStatusArgument) -> Reply {
    job_of(job)?.terminate(status.0);
    DONE
}

pub(super) fn is_in_job(process: Handle, job: Handle) -> Reply {
    const NOT_IN_JOB: NtStatus = NtStatus(0x0000_0123);
    const IN_JOB: NtStatus = NtStatus(0x0000_0124);
    let process = process_of(process)?;
    let is_member = if job.is_null() {
        !process.jobs().is_empty()
    } else {
        let members = job_of(job)?.processes();
        members.iter().any(|member| member.id() == process.id())
    };
    Ok(if is_member { IN_JOB } else { NOT_IN_JOB })
}

fn accounting(job: &Job) -> Fields {
    let processes = job.processes();
    let counters = processes
        .iter()
        .map(|process| Counters::of(process))
        .collect::<Vec<_>>();
    let sum = |value: fn(&Counters) -> u64| counters.iter().map(value).sum::<u64>();
    let (user, kernel) = (sum(|known| known.user), sum(|known| known.kernel));
    Fields::default()
        .word(user)
        .word(kernel)
        .word(user)
        .word(kernel)
        .half(sum(|known| known.faults.into()) as u32)
        .half(job.total())
        .half(processes.len() as u32)
        .half(0)
}

fn transfers(job: &Job) -> Transfers {
    Transfers::of(job.processes().iter().map(|process| &**process))
}

pub(super) fn query(job: Handle, class: u32, to: User<u8>, len: u32, returned: User<u32>) -> Reply {
    room::touch(to, len.into(), 4)?;
    room::touch_len(returned)?;
    let job = job_of(job)?;
    let fields = match class {
        class::ACCOUNTING => accounting(&job),
        class::BASIC_LIMITS => Fields::default().bytes(&job.limits()[..BASIC_LIMITS_LEN]),
        class::EXTENDED_LIMITS if (len as usize) < LIMITS_LEN => {
            Fields::default().bytes(&job.limits()[..EXTENDED_LIMITS_LEN])
        }
        class::EXTENDED_LIMITS => Fields::default().bytes(&job.limits()),
        class::PROCESSES => {
            const HEADER_LEN: usize = 8;
            let processes = job.processes();
            let room = (len as usize).saturating_sub(HEADER_LEN) / 8;
            let listed = processes.len().min(room);
            let header = Fields::default()
                .half(processes.len() as u32)
                .half(listed as u32);
            let list = processes[..listed]
                .iter()
                .fold(header, |fields, process| fields.word(process.id().into()));
            list.reply(to, len, returned)?;
            return if listed < processes.len() {
                Err(NtStatus::BUFFER_OVERFLOW)
            } else {
                DONE
            };
        }
        class::RESTRICTIONS => Fields::default().half(job.restrictions()),
        class::ACCOUNTING_AND_TRANSFERS => transfers(&job).put(accounting(&job)),
        class::EXTENDED_ACCOUNTING => {
            const LEN: usize = 0x1b0;
            let transfers = transfers(&job);
            let processes = job.processes();
            let cycles = processes
                .iter()
                .map(|process| Counters::of(process).cycles());
            transfers
                .put_disk(transfers.put(accounting(&job)))
                .word(0)
                .word(cycles.sum())
                .until(LEN)
        }
        class::GROUPS => Fields::default().short(0),
        class::RATE_CONTROL => Fields::default().word(0),
        class::COMPLETIONS => Fields::default().word(job.told()),
        class::MEMORY => {
            const EXTENDED_LEN: u32 = 0x28;
            let [now, most] = job.memory();
            let usage = Fields::default().word(now).word(most);
            if len < EXTENDED_LEN {
                usage
            } else {
                usage.until(EXTENDED_LEN as usize)
            }
        }
        class::WAKES => {
            const REASONS: [u32; 2] = [4, 7];
            let lens = REASONS.map(|count| 8 + count * 8);
            let known = lens.iter().rfind(|known| **known <= len);
            let counters = known.ok_or(NtStatus::INFO_LENGTH_MISMATCH)? / 8 - 1;
            (0..counters).fold(Fields::default().word(job.wake_channel.0), |fields, _| {
                fields.word(0)
            })
        }
        class::TRANSFER_ATTRIBUTION => {
            const LEN: usize = 0x48;
            Fields::default()
                .half(job.transfer_attribution())
                .until(LEN)
        }
        class::IDENTIFIER => {
            let containers = (0..4).fold(Fields::default(), |fields, _| fields.word(0));
            containers.half(job.number)
        }
        class => {
            tracing::debug!(class, "unknown job information");
            return Err(NtStatus::INVALID_INFO_CLASS);
        }
    };
    fields.reply(to, len, returned)
}

pub(super) fn set(job: Handle, class: u32, from: User<u8>, len: u32) -> Reply {
    let job = job_of(job)?;
    match class {
        class::BASIC_LIMITS | class::EXTENDED_LIMITS => {
            let len = len as usize;
            let is_known = match class {
                class::BASIC_LIMITS => len == BASIC_LIMITS_LEN,
                _ => matches!(len, EXTENDED_LIMITS_LEN | LIMITS_LEN),
            };
            if !is_known {
                return Err(NtStatus::INFO_LENGTH_MISMATCH);
            }
            job.set_limits(&from.read_all(len)?);
        }
        class::RESTRICTIONS => job.restrict(from.cast().read()?),
        class::COMPLETION_PORT => {
            let [key, port] = from.cast::<[u64; 2]>().read()?;
            if port == 0 {
                job.report_to_nobody();
            } else {
                let port = Process::current().handles.get(Handle(port))?;
                job.report_to(port, key)?;
            }
        }
        class::NOTED_LIMITS => {
            const NOTES_MEMORY: u32 = 0x200;
            const MEMORY_AT: usize = 0x18;
            const FLAGS_AT: usize = 0x28;
            let flags = from.byte_offset(FLAGS_AT).cast::<u32>().read()?;
            let limit = from.byte_offset(MEMORY_AT).cast::<u64>().read()?;
            job.note_memory((flags & NOTES_MEMORY != 0).then_some(limit));
        }
        class::FREEZE => {
            const CHANGES: u32 = 1;
            const FREEZE_AT: usize = 4;
            let freezes = from.byte_offset(FREEZE_AT).read()? != 0;
            if from.cast::<u32>().read()? & CHANGES != 0 {
                job.freeze(freezes);
            }
        }
        class::TRANSFER_ATTRIBUTION => job.attribute_transfers(from.cast().read()?),
        class => tracing::debug!(class, "job setting has no effect"),
    }
    DONE
}

pub(super) fn create_set(_count: u32, _jobs: u64, _flags: u32) -> Reply {
    DONE
}
