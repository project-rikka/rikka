use std::io;
use std::os::fd::{AsFd as _, AsRawFd as _, BorrowedFd, OwnedFd};
use std::ptr;
use std::sync::OnceLock;
use std::sync::atomic::{AtomicI32, Ordering};

use libc::c_int;
use rustix::event::{EventfdFlags, eventfd};
use rustix::io::Errno;
use tokio::io::unix::AsyncFd;

const SIGNALS: [c_int; 3] = [libc::SIGTERM, libc::SIGINT, libc::SIGHUP];

const PATIENCE_SECONDS: libc::c_uint = 10;

const UNSET: c_int = -1;

static REQUESTED: AtomicI32 = AtomicI32::new(UNSET);

/// A descriptor that becomes and stays readable once SIGTERM, SIGINT or SIGHUP asks the process
/// to end.
///
/// From the first call on these signals no longer end the process at once, so its event loop has
/// to watch the descriptor and wind up. A process that is still there after ten seconds, or that
/// gets the same signal again, ends as it would have without this call. A signal the process was
/// started to ignore stays ignored.
pub fn termination() -> io::Result<BorrowedFd<'static>> {
    static EVENT: OnceLock<Result<OwnedFd, Errno>> = OnceLock::new();
    match EVENT.get_or_init(listen) {
        Ok(event) => Ok(event.as_fd()),
        Err(error) => Err((*error).into()),
    }
}

/// Waits until the process is asked to end, as [`termination`] tells it. Without a way to listen it
/// never ends, and the signals keep ending the process at once.
///
/// Runs on a Tokio runtime with I/O enabled.
pub async fn terminated() {
    let heard = async {
        let event = unsafe { AsyncFd::register(termination()?) }.map_err(io::Error::from)?;
        event.readable().await.map(drop)
    };
    if let Err(error) = heard.await {
        tracing::warn!("cannot listen for requests to end: {error}");
        std::future::pending().await
    }
}

fn listen() -> Result<OwnedFd, Errno> {
    let event = eventfd(0, EventfdFlags::CLOEXEC | EventfdFlags::NONBLOCK)?;
    REQUESTED.store(event.as_raw_fd(), Ordering::Release);
    for signal in SIGNALS {
        let mut action: libc::sigaction = unsafe { std::mem::zeroed() };
        checked(unsafe { libc::sigaction(signal, ptr::null(), &mut action) })?;
        if action.sa_sigaction == libc::SIG_IGN {
            continue;
        }
        let handler: extern "C" fn(c_int) = on_signal;
        action.sa_sigaction = handler as libc::sighandler_t;
        action.sa_flags = libc::SA_RESTART | libc::SA_RESETHAND;
        checked(unsafe { libc::sigemptyset(&mut action.sa_mask) })?;
        checked(unsafe { libc::sigaction(signal, &action, ptr::null_mut()) })?;
    }
    Ok(event)
}

fn checked(returned: c_int) -> Result<(), Errno> {
    match returned {
        0 => Ok(()),
        _ => Err(Errno::from_io_error(&io::Error::last_os_error()).unwrap_or(Errno::INVAL)),
    }
}

extern "C" fn on_signal(_signal: c_int) {
    let one = 1_u64;
    unsafe {
        let errno = *libc::__errno_location();
        libc::write(
            REQUESTED.load(Ordering::Acquire),
            (&raw const one).cast(),
            size_of::<u64>(),
        );
        libc::alarm(PATIENCE_SECONDS);
        *libc::__errno_location() = errno;
    }
}
