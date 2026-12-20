use std::io;
use std::iter;
use std::os::fd::OwnedFd;
use std::sync::mpsc::{self, TryRecvError};
use std::sync::{Arc, OnceLock};

use rikka_clipboard_core::Lazy;
use rikka_worker::{EventFd, EventNotifier};
use rustix::event::{PollFd, PollFlags, poll};
use rustix::fs::OFlags;
use rustix::io::Errno;

const THREAD: &str = "rikka-clipboard-send";

pub(super) enum Job {
    Data(Arc<[u8]>),
    Render { lazy: Lazy, mime: String },
}

pub(super) fn send(job: Job, fd: OwnedFd) {
    let Some(sender) = sender() else {
        return;
    };
    if sender.jobs.send((job, fd)).is_err() {
        tracing::warn!("clipboard sender stopped");
        return;
    }
    if let Err(error) = sender.notifier.notify() {
        tracing::warn!(%error, "failed to wake the clipboard sender");
    }
}

struct Sender {
    jobs: mpsc::Sender<(Job, OwnedFd)>,
    notifier: EventNotifier,
}

fn sender() -> Option<&'static Sender> {
    static SENDER: OnceLock<Option<Sender>> = OnceLock::new();
    SENDER
        .get_or_init(|| {
            start()
                .inspect_err(|error| tracing::warn!(%error, "failed to start clipboard sender"))
                .ok()
        })
        .as_ref()
}

fn start() -> io::Result<Sender> {
    let (notifier, wake) = rikka_worker::event_fd()?;
    let (jobs, queued) = mpsc::channel();
    std::thread::Builder::new()
        .name(THREAD.into())
        .spawn(move || serve(&wake, &queued))?;
    Ok(Sender { jobs, notifier })
}

fn serve(wake: &EventFd, queued: &mpsc::Receiver<(Job, OwnedFd)>) {
    let mut pending: Vec<Transfer> = Vec::new();
    loop {
        let mut fds: Vec<PollFd<'_>> = iter::once(PollFd::new(wake, PollFlags::IN))
            .chain(
                pending
                    .iter()
                    .map(|transfer| PollFd::new(&transfer.fd, PollFlags::OUT)),
            )
            .collect();
        match poll(&mut fds, None) {
            Ok(_) | Err(Errno::INTR) => {}
            Err(error) => {
                tracing::warn!(%error, "clipboard sender stopped");
                return;
            }
        }
        let woke = !fds[0].revents().is_empty();
        let ready: Vec<bool> = fds[1..].iter().map(|fd| !fd.revents().is_empty()).collect();
        drop(fds);
        let mut ready = ready.into_iter();
        pending.retain_mut(|transfer| !ready.next().unwrap_or(false) || transfer.advance());
        if !woke {
            continue;
        }
        wake.drain();
        loop {
            match queued.try_recv() {
                Ok((job, fd)) => {
                    if let Some(mut transfer) = Transfer::start(job, fd)
                        && transfer.advance()
                    {
                        pending.push(transfer);
                    }
                }
                Err(TryRecvError::Empty) => break,
                Err(TryRecvError::Disconnected) => return,
            }
        }
    }
}

struct Transfer {
    data: Arc<[u8]>,
    written: usize,
    fd: OwnedFd,
}

impl Transfer {
    fn start(job: Job, fd: OwnedFd) -> Option<Transfer> {
        let data = match job {
            Job::Data(data) => data,
            Job::Render { lazy, mime } => match lazy.render(&mime) {
                Some(data) => data,
                None => {
                    tracing::debug!(mime, "clipboard content could not be rendered");
                    return None;
                }
            },
        };
        let nonblocking = rustix::fs::fcntl_getfl(&fd)
            .and_then(|flags| rustix::fs::fcntl_setfl(&fd, flags | OFlags::NONBLOCK));
        if let Err(error) = nonblocking {
            tracing::debug!(%error, "failed to prepare clipboard transfer");
            return None;
        }
        Some(Transfer {
            data,
            written: 0,
            fd,
        })
    }

    fn advance(&mut self) -> bool {
        while self.written < self.data.len() {
            match rustix::io::write(&self.fd, &self.data[self.written..]) {
                Ok(0) => return false,
                Ok(written) => self.written += written,
                Err(Errno::AGAIN) => return true,
                Err(Errno::INTR) => {}
                Err(error) => {
                    tracing::debug!(%error, "clipboard transfer interrupted");
                    return false;
                }
            }
        }
        false
    }
}
