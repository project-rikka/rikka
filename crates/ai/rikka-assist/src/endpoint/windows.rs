use std::fs::{self, File, OpenOptions};
use std::io;
use std::os::windows::fs::OpenOptionsExt as _;
use std::os::windows::io::AsHandle as _;
use std::path::{Path, PathBuf};
use std::time::Duration;

use rikka_win32_identity::{Identity, OwnerOnly, owner_of, server_process_id};
use tokio::net::windows::named_pipe::{ClientOptions, NamedPipeServer, ServerOptions};
use windows::Win32::Foundation::ERROR_PIPE_BUSY;
use windows::Win32::Storage::FileSystem::{
    FILE_FLAG_DELETE_ON_CLOSE, FILE_SHARE_DELETE, FILE_SHARE_READ,
};

use super::{Endpoint, FOLDER, Reader, Writer};

pub(super) const EXTENSION: &str = "endpoint";

const BUSY_PAUSE: Duration = Duration::from_millis(50);

const BUSY_ATTEMPTS: usize = 40;

pub(crate) struct Listener {
    pipe: String,
    descriptor: OwnerOnly,
    waiting: tokio::sync::Mutex<NamedPipeServer>,
    _marker: File,
}

pub(super) fn folder() -> Option<PathBuf> {
    let paths = rikka_dirs::Paths::resolve().ok()?;
    Some(paths.state_dir().join(FOLDER))
}

pub(super) fn prepare(folder: &Path) -> io::Result<()> {
    fs::create_dir_all(folder)
}

pub(super) async fn connect(endpoint: &Endpoint) -> io::Result<(Reader, Writer)> {
    let identity = Identity::current()?;
    let pipe = pipe_name(&identity, endpoint.path())?;
    let mut attempts = 0;
    let client = loop {
        attempts += 1;
        match ClientOptions::new().open(&pipe) {
            Ok(client) => break client,
            Err(error)
                if error.raw_os_error() == Some(ERROR_PIPE_BUSY.0 as i32)
                    && attempts < BUSY_ATTEMPTS =>
            {
                tokio::time::sleep(BUSY_PAUSE).await;
            }
            Err(error) if error.kind() == io::ErrorKind::NotFound => {
                return Err(io::Error::new(io::ErrorKind::ConnectionRefused, error));
            }
            Err(error) => return Err(error),
        }
    };

    let owner = owner_of(client.as_handle())?;
    if owner != identity.sid {
        return Err(io::Error::new(
            io::ErrorKind::PermissionDenied,
            format!("the app tools pipe is owned by {owner}, not the current user"),
        ));
    }
    let server = server_process_id(client.as_handle())?;
    if server != endpoint.pid {
        return Err(io::Error::new(
            io::ErrorKind::PermissionDenied,
            format!(
                "the app tools pipe is served by process {server}, not {}",
                endpoint.pid
            ),
        ));
    }

    let (reader, writer) = tokio::io::split(client);
    Ok((Box::new(reader), Box::new(writer)))
}

pub(super) fn forget(endpoint: &Endpoint) {
    tracing::debug!(
        "the app tools pipe of {} is gone",
        endpoint.path().display()
    );
}

impl Listener {
    pub(crate) fn bind(folder: &Path, kit: &str) -> io::Result<Listener> {
        prepare(folder)?;
        let identity = Identity::current()?;
        let marker = folder.join(Endpoint::file_name(kit, std::process::id()));
        let pipe = pipe_name(&identity, &marker)?;
        let descriptor = OwnerOnly::new(&identity.sid)?;
        let first = create(&pipe, &descriptor, true)?;
        let marker = OpenOptions::new()
            .write(true)
            .create_new(true)
            .share_mode(FILE_SHARE_READ.0 | FILE_SHARE_DELETE.0)
            .custom_flags(FILE_FLAG_DELETE_ON_CLOSE.0)
            .open(&marker)?;
        Ok(Listener {
            pipe,
            descriptor,
            waiting: tokio::sync::Mutex::new(first),
            _marker: marker,
        })
    }

    pub(crate) async fn accept(&self) -> io::Result<(Reader, Writer)> {
        let mut waiting = self.waiting.lock().await;
        waiting.connect().await?;
        let next = create(&self.pipe, &self.descriptor, false)?;
        let connected = std::mem::replace(&mut *waiting, next);
        let (reader, writer) = tokio::io::split(connected);
        Ok((Box::new(reader), Box::new(writer)))
    }
}

fn create(pipe: &str, descriptor: &OwnerOnly, first: bool) -> io::Result<NamedPipeServer> {
    let mut attributes = descriptor.attributes();
    let mut options = ServerOptions::new();
    options
        .first_pipe_instance(first)
        .reject_remote_clients(true);
    unsafe { options.create_with_security_attributes_raw(pipe, (&raw mut attributes).cast()) }
}

fn pipe_name(identity: &Identity, marker: &Path) -> io::Result<String> {
    let stem = marker
        .file_stem()
        .and_then(|stem| stem.to_str())
        .ok_or_else(|| io::Error::new(io::ErrorKind::InvalidInput, "unnamed app tools marker"))?;
    Ok(format!(
        r"\\.\pipe\rikka-assist.{}.{}.{stem}",
        identity.sid, identity.session
    ))
}
