use core::mem::offset_of;
use core::ptr::{self, NonNull};

use rikka_nt_executive::Tag;

use super::buffer::Buffer;
use super::{AddressOf, Events};
use crate::dispatcher::{self, Header, kind};
use crate::io::{self, Device, Irp};
use crate::level::Spin;
use crate::list::ListEntry;
use crate::memory;
use crate::status::CANCELLED;

const TAG: Tag = Tag(u32::from_le_bytes(*b"SoJo"));

#[derive(Clone, Copy)]
pub(super) struct Opening {
    pub(super) role: super::Role,
    pub(super) family: u16,
    pub(super) kind: u16,
    pub(super) protocol: u32,
    pub(super) context: u64,
    pub(super) events: Events,
    pub(super) mask: u32,
    pub(super) local: Option<AddressOf>,
    pub(super) remote: Option<AddressOf>,
}

#[derive(Clone, Copy)]
pub(super) struct Control {
    pub(super) request: u32,
    pub(super) code: u32,
    pub(super) level: u32,
    pub(super) input: [u64; 2],
    pub(super) output: [u64; 2],
    pub(super) output_len: *mut u64,
}

#[derive(Clone, Copy)]
pub(super) enum Wish {
    Open(Opening),
    Bind(AddressOf),
    Connect(AddressOf, Option<Buffer>),
    TellLocalAddress(*mut u8),
    TellRemoteAddress(*mut u8),
    Send(Buffer),
    Disconnect {
        last: Option<Buffer>,
        is_abortive: bool,
    },
    Control(Control),
    AwaitChange(u32),
    AwaitTransports,
    Receive {
        to: Buffer,
        fills: bool,
    },
    Accept {
        context: u64,
        events: Events,
        addresses: [*mut u8; 2],
    },
}

#[repr(C)]
pub(super) struct Job {
    line: ListEntry,
    home: *mut Line,
    irp: *mut Irp,
    pub(super) wish: Wish,
    pub(super) done: u64,
}

impl Job {
    pub(super) fn new(irp: *mut Irp, wish: Wish) -> Option<NonNull<Self>> {
        let job = memory::take(size_of::<Self>(), TAG)?.cast::<Self>();
        unsafe {
            job.write(Self {
                line: ListEntry::NONE,
                home: ptr::null_mut(),
                irp,
                wish,
                done: 0,
            });
        }
        Some(job)
    }

    pub(super) unsafe fn finish(this: NonNull<Self>, result: Result<u64, u32>) {
        unsafe {
            let irp = this.as_ref().irp;
            memory::give_back(this.cast());
            finish(irp, result);
        }
    }
}

pub(super) unsafe fn finish(irp: *mut Irp, result: Result<u64, u32>) {
    if irp.is_null() {
        return;
    }
    unsafe {
        (*irp).status = result.err().unwrap_or(0);
        (*irp).information = result.unwrap_or(0);
        io::complete(irp);
    }
}

unsafe extern "win64" fn cancel(_: *mut Device, irp: *mut Irp) {
    unsafe {
        let job = NonNull::new_unchecked(Irp::context(irp) as *mut Job);
        {
            let _entries = (*job.as_ref().home).entries.lock();
            ListEntry::remove(&raw mut (*job.as_ptr()).line);
        }
        Irp::finish_cancelling(irp);
        Job::finish(job, Err(CANCELLED));
    }
}

pub(super) struct Line {
    entries: Spin<ListEntry>,
    news: Header,
}

impl Line {
    pub(super) unsafe fn begin(this: *mut Self) {
        unsafe {
            (&raw mut (*this).entries).write(Spin::new(ListEntry::NONE));
            ListEntry::begin(&raw mut *(*this).entries.lock());
            Header::begin(&raw mut (*this).news, kind::SYNCHRONIZATION_EVENT, 0);
        }
    }

    unsafe fn insert(this: *mut Self, job: NonNull<Job>, is_first: bool) {
        unsafe {
            let irp = job.as_ref().irp;
            let is_cancelled = {
                let mut entries = (*this).entries.lock();
                let head = &raw mut *entries;
                let place = if is_first { (*head).next } else { head };
                let entry = &raw mut (*job.as_ptr()).line;
                (*job.as_ptr()).home = this;
                ListEntry::insert_before(place, entry);
                Irp::set_context(irp, job.as_ptr() as u64);
                Irp::set_cancel(irp, cancel as *const () as u64);
                let is_cancelled = Irp::is_cancelled(irp) && Irp::take_cancel(irp);
                if is_cancelled {
                    ListEntry::remove(entry);
                }
                is_cancelled
            };
            if is_cancelled {
                Job::finish(job, Err(CANCELLED));
            }
        }
    }

    pub(super) unsafe fn add(this: *mut Self, job: NonNull<Job>) {
        unsafe {
            Self::insert(this, job, false);
            Self::signal(this);
        }
    }

    pub(super) unsafe fn take(this: *mut Self) -> Option<NonNull<Job>> {
        unsafe {
            let mut entries = (*this).entries.lock();
            let head = &raw mut *entries;
            loop {
                let first = (!ListEntry::is_empty(head)).then(|| (*head).next)?;
                ListEntry::remove(first);
                let job = first.byte_sub(offset_of!(Job, line)).cast::<Job>();
                if Irp::take_cancel((*job).irp) {
                    return NonNull::new(job);
                }
            }
        }
    }

    pub(super) unsafe fn put_back(this: *mut Self, job: NonNull<Job>) {
        unsafe { Self::insert(this, job, true) };
    }

    pub(super) unsafe fn refuse_all(this: *mut Self) {
        unsafe {
            while let Some(job) = Self::take(this) {
                Job::finish(job, Err(CANCELLED));
            }
        }
        drop(io::CANCELLING.lock());
    }

    pub(super) unsafe fn has_jobs(this: *mut Self) -> bool {
        unsafe {
            let entries = (*this).entries.lock();
            !ListEntry::is_empty(&raw const *entries)
        }
    }

    pub(super) unsafe fn signal(this: *mut Self) {
        unsafe { dispatcher::set_signal(&raw mut (*this).news, 1) };
    }

    pub(super) unsafe fn wait(this: *mut Self) {
        unsafe { dispatcher::wait_for(&raw mut (*this).news) };
    }
}
