use std::os::fd::{AsFd as _, OwnedFd};
use std::sync::Arc;

use rikka_nt_abi::{Handle, NtStatus};
use rikka_nt_shared::{Condvar, Mutex, Private, process_id};

use crate::cpu::{User, blocked, copy_out};
use crate::devices::Device;
use crate::files::File;
use crate::io::{BlockForm, Request, Target};
use crate::narrow::Width;
use crate::objects::Object;
use crate::process::Process;

#[derive(Debug)]
struct Channel {
    number: u64,
    process: u32,
    closed: fn(u64),
}

impl Device for Channel {
    fn close(&self) {
        if self.process == process_id() {
            (self.closed)(self.number);
        }
    }
}

/// Hands out a file the program starts operations on, which a library of ours
/// knows by `number` and hears `closed` of once the last handle is gone.
pub fn open_channel(number: u64, closed: fn(u64)) -> Handle {
    const ALL_ACCESS: u32 = 0x1f_01ff;
    let _shared = Private::leave();
    let channel = Arc::new(Channel {
        number,
        process: process_id(),
        closed,
    });
    let file = File::on_device(channel, ALL_ACCESS, 0);
    let handles = &Process::current().handles;
    handles.insert(Arc::new(Object::File(file)), ALL_ACCESS, false)
}

/// The number [`open_channel`] was given for the file a handle means.
pub fn channel_number(handle: Handle) -> Result<u64, NtStatus> {
    let _shared = Private::leave();
    let object = Process::current().handles.get(handle)?;
    let device = object.expect::<File>()?.device().cloned();
    let device = device.ok_or(NtStatus::INVALID_HANDLE)?;
    let device: &dyn std::any::Any = &*device;
    let channel = device.downcast_ref::<Channel>();
    let channel = channel.filter(|channel| channel.process == process_id());
    channel
        .map(|channel| channel.number)
        .ok_or(NtStatus::INVALID_HANDLE)
}

/// The file of the host behind a handle of a file on a disk.
pub fn file_behind(handle: Handle) -> Result<OwnedFd, NtStatus> {
    let _shared = Private::leave();
    let object = Process::current().handles.get(handle)?;
    let file = object.expect::<File>()?.disk()?.as_fd();
    file.try_clone_to_owned()
        .map_err(|_| NtStatus::INSUFFICIENT_RESOURCES)
}

#[derive(Debug, Default)]
struct Answered {
    answer: Mutex<Option<(NtStatus, usize)>>,
    changed: Condvar,
}

#[derive(Clone, Debug)]
enum Listener {
    Overlapped(Arc<Request>),
    Caller(Arc<Answered>),
}

/// Something a program started on a channel and hears of when it is done, by
/// its `OVERLAPPED` or, without one, by the call that started it.
#[derive(Clone, Debug)]
pub struct Operation {
    listener: Listener,
    to: u64,
    len: usize,
}

impl Operation {
    /// Starts an operation that writes at most `len` bytes `to` the program.
    pub fn start(channel: Handle, overlapped: u64, to: u64, len: usize) -> Result<Self, NtStatus> {
        let _shared = Private::leave();
        if overlapped == 0 {
            return Ok(Self {
                listener: Listener::Caller(Arc::default()),
                to,
                len,
            });
        }
        let width = Width::of_process();
        let event_at = match width {
            Width::Narrow => 16,
            Width::Wide => 24,
        };
        let event = width.read(overlapped + event_at)?;
        let is_silent = event & 1 != 0;
        let target = Target {
            event: Handle(event & !1),
            routine: 0,
            context: if is_silent { 0 } else { overlapped },
            block: User::new(overlapped),
            form: BlockForm::Own,
            to,
            len,
        };
        let object = Process::current().handles.get(channel)?;
        let request = Request::new(target, &object.expect::<File>()?.completion, false)?;
        Ok(Self {
            listener: Listener::Overlapped(request),
            to,
            len,
        })
    }

    pub fn buffer(&self) -> u64 {
        self.to
    }

    pub fn capacity(&self) -> usize {
        self.len
    }

    /// Lets the call that started it return before it is done.
    pub fn defer(&self) {
        let _shared = Private::leave();
        if let Listener::Overlapped(request) = &self.listener {
            request.defer();
        }
    }

    /// Takes the operation to complete it, unless the program took it back.
    #[must_use]
    pub fn claim(&self) -> bool {
        match &self.listener {
            Listener::Overlapped(request) => request.claim(),
            Listener::Caller(_) => true,
        }
    }

    /// Completes a claimed operation, which moved `moved` bytes or needs that
    /// many.
    pub fn complete(&self, status: NtStatus, bytes: &[u8], moved: usize) {
        let _shared = Private::leave();
        match &self.listener {
            Listener::Overlapped(request) => request.complete_moved(status, bytes, moved),
            Listener::Caller(answered) => {
                let bytes = &bytes[..bytes.len().min(self.len)];
                let status = copy_out(self.to, bytes).err().unwrap_or(status);
                *answered.answer.lock() = Some((status, moved));
                answered.changed.notify_all();
            }
        }
    }

    /// Waits for the end of an operation without `OVERLAPPED`; others go on
    /// without the caller.
    pub fn wait(&self) -> Option<(NtStatus, usize)> {
        let Listener::Caller(answered) = &self.listener else {
            return None;
        };
        blocked(|| {
            let answer = answered.answer.lock();
            *answered
                .changed
                .wait_while(answer, |answer| answer.is_none())
        })
    }
}
