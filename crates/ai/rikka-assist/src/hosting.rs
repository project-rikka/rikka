use std::io;
use std::os::fd::{AsRawFd, FromRawFd, OwnedFd, RawFd};
use std::os::unix::net::UnixStream as StdStream;
use std::os::unix::process::CommandExt as _;
use std::process::Command;
use std::sync::OnceLock;

use rikka_mcp::protocol::Implementation;
use rikka_mcp::{Client, StreamLink};
use rustix::io::{FdFlags, fcntl_getfd, fcntl_setfd};
use tokio::net::UnixStream;

use crate::reaching::AppLink;

const SOCKET_ENV: &str = "RIKKA_ASSIST_SOCKET";

const CLIENT_NAME: &str = "rikka-assist-host";

static INHERITED: OnceLock<Option<OwnedFd>> = OnceLock::new();

/// The line to an app its host starts for its own use.
///
/// The app offers its tools on this line alone and stays out of the session's list of running
/// apps.
#[derive(Debug)]
pub struct HostLine(StdStream);

impl HostLine {
    /// Gives `command` the other end of a new line.
    pub fn open(command: &mut Command) -> io::Result<HostLine> {
        let (ours, theirs) = StdStream::pair()?;
        command.env(SOCKET_ENV, theirs.as_raw_fd().to_string());
        unsafe {
            command.pre_exec(move || {
                let flags = fcntl_getfd(&theirs)?;
                fcntl_setfd(&theirs, flags - FdFlags::CLOEXEC)?;
                Ok(())
            });
        }
        Ok(HostLine(ours))
    }

    /// Waits for the app to offer its first window's tools.
    pub async fn answered(self) -> Result<AppLink, String> {
        let stream = self
            .0
            .set_nonblocking(true)
            .and_then(|()| UnixStream::from_std(self.0))
            .map_err(|error| error.to_string())?;
        let (reader, writer) = stream.into_split();
        let (link, arrivals) = StreamLink::new(reader, writer);
        let identity = Implementation::new(CLIENT_NAME, env!("CARGO_PKG_VERSION"));
        let (client, _notes) = Client::open(link, arrivals, identity);
        client
            .discover()
            .await
            .map_err(|failure| failure.to_string())?;
        Ok(AppLink::new(client))
    }
}

pub(crate) fn claim() {
    INHERITED.get_or_init(take);
}

pub(crate) fn is_hosted() -> bool {
    INHERITED.get_or_init(take).is_some()
}

pub(crate) fn inherited() -> Option<io::Result<StdStream>> {
    let line = INHERITED.get_or_init(take).as_ref()?;
    Some(line.try_clone().map(StdStream::from))
}

fn take() -> Option<OwnedFd> {
    let number: RawFd = std::env::var(SOCKET_ENV).ok()?.parse().ok()?;
    unsafe { std::env::remove_var(SOCKET_ENV) };
    let line = unsafe { OwnedFd::from_raw_fd(number) };
    match fcntl_setfd(&line, FdFlags::CLOEXEC) {
        Ok(()) => Some(line),
        Err(error) => {
            tracing::warn!(%error, "ignoring an unusable {SOCKET_ENV}");
            std::mem::forget(line);
            None
        }
    }
}
