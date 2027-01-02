use std::collections::{BTreeSet, HashMap};
use std::os::fd::{AsFd, OwnedFd};
use std::sync::{Arc, OnceLock, Weak};
use std::time::{Duration, Instant};

use rikka_nt_abi::NtStatus;
use rikka_nt_shared::Mutex;
use rustix::event::epoll::{self, CreateFlags, EventData, EventFlags};
use rustix::event::{EventfdFlags, eventfd};

use super::{Poll, Socket};

const WAKE: u64 = 0;

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
enum Waiter {
    Poll(u64),
    Socket(u64),
}

#[derive(Default)]
struct Watched {
    sockets: HashMap<u64, Weak<Socket>>,
    polls: HashMap<u64, Weak<Poll>>,
    due: BTreeSet<(Instant, Waiter)>,
}

pub(super) struct Reactor {
    events: OwnedFd,
    wake: OwnedFd,
    watched: Mutex<Watched>,
}

pub(super) fn current() -> Result<&'static Reactor, NtStatus> {
    static REACTOR: OnceLock<Option<Reactor>> = OnceLock::new();
    const NAME: &str = "rikka-nt-sockets";
    let reactor = REACTOR.get_or_init(|| {
        let events = epoll::create(CreateFlags::CLOEXEC).ok()?;
        let wake = eventfd(0, EventfdFlags::CLOEXEC | EventfdFlags::NONBLOCK).ok()?;
        epoll::add(&events, &wake, EventData::new_u64(WAKE), EventFlags::IN).ok()?;
        rikka_nt_shared::spawn(std::thread::Builder::new().name(NAME.to_owned()), || {
            if let Ok(reactor) = current() {
                reactor.run();
            }
        })
        .ok()?;
        Some(Reactor {
            events,
            wake,
            watched: Mutex::default(),
        })
    });
    reactor.as_ref().ok_or(NtStatus::INSUFFICIENT_RESOURCES)
}

impl Reactor {
    pub(super) fn watch(&self, socket: &Arc<Socket>) -> Result<(), NtStatus> {
        let changes =
            EventFlags::IN | EventFlags::OUT | EventFlags::PRI | EventFlags::RDHUP | EventFlags::ET;
        let mut watched = self.watched.lock();
        if watched.sockets.contains_key(&socket.number) {
            return Ok(());
        }
        let file = socket
            .file
            .get()
            .map_err(|_| NtStatus::INSUFFICIENT_RESOURCES)?;
        let data = EventData::new_u64(socket.number);
        epoll::add(&self.events, file, data, changes).map_err(|error| {
            tracing::warn!("failed to watch socket: {error}");
            NtStatus::INSUFFICIENT_RESOURCES
        })?;
        let known = Arc::downgrade(socket);
        watched.sockets.insert(socket.number, known);
        Ok(())
    }

    pub(super) fn forget(&self, socket: &Socket) {
        let mut watched = self.watched.lock();
        let was_watched = watched.sockets.remove(&socket.number).is_some();
        if was_watched && let Ok(file) = socket.file.get() {
            let _ = epoll::delete(&self.events, file);
        }
    }

    pub(super) fn end_at(&self, end: Instant, poll: &Arc<Poll>) {
        let known = Arc::downgrade(poll);
        self.watched.lock().polls.insert(poll.number, known);
        self.wake_at(end, Waiter::Poll(poll.number));
    }

    pub(super) fn advance_at(&self, time: Instant, socket: u64) {
        self.wake_at(time, Waiter::Socket(socket));
    }

    fn wake_at(&self, time: Instant, waiter: Waiter) {
        let place = (time, waiter);
        let mut watched = self.watched.lock();
        let is_first = watched.due.first().is_none_or(|first| place < *first);
        watched.due.insert(place);
        drop(watched);
        if is_first {
            let _ = rustix::io::write(&self.wake, &1u64.to_ne_bytes());
        }
    }

    pub(super) fn forget_poll(&self, end: Instant, number: u64) {
        let mut watched = self.watched.lock();
        watched.due.remove(&(end, Waiter::Poll(number)));
        watched.polls.remove(&number);
    }

    fn call_waiters(&self) -> Option<Duration> {
        loop {
            let mut watched = self.watched.lock();
            let (time, waiter) = *watched.due.first()?;
            let left = time.saturating_duration_since(Instant::now());
            if !left.is_zero() {
                return Some(left);
            }
            watched.due.pop_first();
            match waiter {
                Waiter::Poll(number) => {
                    let poll = watched.polls.remove(&number);
                    drop(watched);
                    if let Some(poll) = poll.and_then(|poll| poll.upgrade()) {
                        poll.end();
                    }
                }
                Waiter::Socket(number) => {
                    let socket = watched.sockets.get(&number).and_then(Weak::upgrade);
                    drop(watched);
                    if let Some(socket) = socket {
                        socket.advance();
                    }
                }
            }
        }
    }

    fn run(&self) {
        const AT_ONCE: usize = 64;
        let mut events = Vec::with_capacity(AT_ONCE);
        loop {
            let limit = self.call_waiters().map(|left| rustix::time::Timespec {
                tv_sec: left.as_secs() as i64,
                tv_nsec: left.subsec_nanos().into(),
            });
            events.clear();
            let space = rustix::buffer::spare_capacity(&mut events);
            match epoll::wait(&self.events, space, limit.as_ref()) {
                Ok(_) | Err(rustix::io::Errno::INTR) => {}
                Err(error) => {
                    tracing::error!("failed to watch sockets: {error}");
                    return;
                }
            }
            for event in &events {
                let number = event.data.u64();
                if number == WAKE {
                    let mut count = [0; 8];
                    let _ = rustix::io::read(self.wake.as_fd(), &mut count);
                    continue;
                }
                let socket = self
                    .watched
                    .lock()
                    .sockets
                    .get(&number)
                    .and_then(Weak::upgrade);
                if let Some(socket) = socket {
                    socket.advance();
                }
            }
        }
    }
}
