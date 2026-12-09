#[cfg(unix)]
mod unix;
#[cfg(windows)]
mod windows;

use std::ffi::OsStr;
use std::io;
use std::path::{Path, PathBuf};

use rikka_mcp::protocol::Implementation;
use rikka_mcp::{Client, Failure, Greeting, LinkError, Notes, StreamLink};
use rikka_watch::{Change, ChangeKind, Event, Reach, Watcher};
use tokio::io::{AsyncRead, AsyncWrite};
use tokio::runtime::Runtime;
use tokio::sync::mpsc;

#[cfg(unix)]
use unix as platform;
#[cfg(windows)]
use windows as platform;

pub(crate) use platform::Listener;

const FOLDER: &str = "assist";

const WORKERS: usize = 2;

pub(crate) type Reader = Box<dyn AsyncRead + Send + Unpin>;

pub(crate) type Writer = Box<dyn AsyncWrite + Send + Unpin>;

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Endpoint {
    kit: String,
    pid: u32,
    path: PathBuf,
}

pub(crate) fn folder() -> Option<PathBuf> {
    platform::folder()
}

pub(crate) fn prepare(folder: &Path) -> io::Result<()> {
    platform::prepare(folder)
}

pub(crate) fn runtime(name: &str) -> io::Result<Runtime> {
    tokio::runtime::Builder::new_multi_thread()
        .worker_threads(WORKERS)
        .thread_name(name)
        .enable_all()
        .build()
}

pub(crate) fn appearing(
    folder: &Path,
) -> rikka_watch::Result<(Watcher, mpsc::UnboundedReceiver<Endpoint>)> {
    let (sender, appeared) = mpsc::unbounded_channel();
    let watcher = Watcher::spawn(move |event| {
        if let Event::Changed(Change {
            path,
            kind: ChangeKind::Created,
        }) = event
            && let Some(endpoint) = Endpoint::parse(&path)
        {
            let _ = sender.send(endpoint);
        }
    })?;
    watcher.watch(folder, Reach::Entries)?;
    Ok((watcher, appeared))
}

pub(crate) fn listed(folder: &Path) -> Vec<Endpoint> {
    let mut endpoints: Vec<Endpoint> = std::fs::read_dir(folder)
        .into_iter()
        .flatten()
        .flatten()
        .filter_map(|entry| Endpoint::parse(&entry.path()))
        .collect();
    endpoints.sort_by(|left, right| left.path.cmp(&right.path));
    endpoints
}

impl Endpoint {
    pub(crate) fn file_name(kit: &str, pid: u32) -> String {
        format!("{}-{pid}.{}", kit.to_ascii_lowercase(), platform::EXTENSION)
    }

    pub(crate) fn parse(path: &Path) -> Option<Endpoint> {
        if path.extension() != Some(OsStr::new(platform::EXTENSION)) {
            return None;
        }
        let stem = path.file_stem()?.to_str()?;
        let (kit, pid) = stem.rsplit_once('-')?;
        if kit.is_empty() {
            return None;
        }
        Some(Endpoint {
            kit: kit.to_owned(),
            pid: pid.parse().ok()?,
            path: path.to_path_buf(),
        })
    }

    pub(crate) fn serves(&self, kit: &str) -> bool {
        self.kit.eq_ignore_ascii_case(kit)
    }

    pub(crate) fn path(&self) -> &Path {
        &self.path
    }

    pub(crate) async fn client(&self, name: &str) -> Result<(Client, Notes, Greeting), Failure> {
        let (reader, writer) = self
            .connect()
            .await
            .map_err(|error| Failure::Link(LinkError::Io(error)))?;
        let (link, arrivals) = StreamLink::new(reader, writer);
        let identity = Implementation::new(name, env!("CARGO_PKG_VERSION"));
        let (client, notes) = Client::open(link, arrivals, identity);
        let greeting = client.discover().await?;
        Ok((client, notes, greeting))
    }

    async fn connect(&self) -> io::Result<(Reader, Writer)> {
        let connected = platform::connect(self).await;
        if let Err(error) = &connected
            && error.kind() == io::ErrorKind::ConnectionRefused
        {
            platform::forget(self);
        }
        connected
    }
}
