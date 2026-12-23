use std::io;
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::mpsc::{self, SyncSender};
use std::thread::{self, JoinHandle};
use std::time::Duration;

use rikka_mcp::Server;
use tokio::sync::oneshot;

use crate::endpoint::{self, Listener};
use crate::error::{Error, Result};
use crate::serving::Shared;
use crate::serving::tools::SeatTools;

const RUNTIME_NAME: &str = "rikka-assist-work";

const ACCEPT_PAUSE: Duration = Duration::from_millis(250);

const WINDING_DOWN: Duration = Duration::from_secs(1);

#[derive(Debug)]
pub(crate) struct Host {
    stop: Option<oneshot::Sender<()>>,
    thread: Option<JoinHandle<()>>,
}

impl Host {
    pub(crate) fn start(shared: Arc<Shared>) -> Result<Host> {
        let door = Door::find()?;
        let (stop, stopped) = oneshot::channel();
        let (ready, readied) = mpsc::sync_channel(1);
        let thread = thread::Builder::new()
            .name("rikka-assist".to_owned())
            .spawn(move || serve(shared, door, stopped, &ready))?;

        match readied.recv() {
            Ok(Ok(())) => Ok(Host {
                stop: Some(stop),
                thread: Some(thread),
            }),
            Ok(Err(error)) => {
                let _ = thread.join();
                Err(error.into())
            }
            Err(_) => {
                let _ = thread.join();
                Err(io::Error::other("the tools stopped before they were offered").into())
            }
        }
    }
}

enum Door {
    Published(PathBuf),
    #[cfg(unix)]
    Inherited(std::os::unix::net::UnixStream),
}

impl Door {
    fn find() -> Result<Door> {
        #[cfg(unix)]
        if let Some(line) = crate::hosting::inherited() {
            return Ok(Door::Inherited(line?));
        }
        Ok(Door::Published(
            endpoint::folder().ok_or(Error::Sessionless)?,
        ))
    }

    fn open(self, kit: &str) -> io::Result<Opened> {
        match self {
            Door::Published(folder) => Listener::bind(&folder, kit).map(Opened::Listening),
            #[cfg(unix)]
            Door::Inherited(line) => {
                line.set_nonblocking(true)?;
                tokio::net::UnixStream::from_std(line).map(Opened::Connected)
            }
        }
    }
}

enum Opened {
    Listening(Listener),
    #[cfg(unix)]
    Connected(tokio::net::UnixStream),
}

impl Opened {
    async fn serve(self, server: &Server) {
        match self {
            Opened::Listening(listener) => accepting(&listener, server).await,
            #[cfg(unix)]
            Opened::Connected(line) => {
                let (reader, writer) = line.into_split();
                if let Err(error) = server.serve(reader, writer).await {
                    tracing::debug!("the line to the host failed: {error}");
                }
            }
        }
    }
}

impl Drop for Host {
    fn drop(&mut self) {
        if let Some(stop) = self.stop.take() {
            let _ = stop.send(());
        }
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
    }
}

fn serve(
    shared: Arc<Shared>,
    door: Door,
    stopped: oneshot::Receiver<()>,
    ready: &SyncSender<io::Result<()>>,
) {
    let working = match endpoint::runtime(RUNTIME_NAME) {
        Ok(working) => working,
        Err(error) => {
            let _ = ready.send(Err(error));
            return;
        }
    };

    let kit = shared.offering().kit().to_owned();
    let opened = match working.block_on(async { door.open(&kit) }) {
        Ok(opened) => opened,
        Err(error) => {
            let _ = ready.send(Err(error));
            return;
        }
    };
    let _ = ready.send(Ok(()));

    let server = Server::new(Arc::new(SeatTools::new(shared)));
    working.block_on(async move {
        tokio::select! {
            () = opened.serve(&server) => {}
            _ = stopped => {}
        }
    });
    working.shutdown_timeout(WINDING_DOWN);
}

async fn accepting(listener: &Listener, server: &Server) {
    loop {
        match listener.accept().await {
            Ok((reader, writer)) => {
                let server = server.clone();
                tokio::spawn(async move {
                    if let Err(error) = server.serve(reader, writer).await {
                        tracing::debug!("an app tools connection failed: {error}");
                    }
                });
            }
            Err(error) if error.kind() == io::ErrorKind::ConnectionAborted => {
                tracing::debug!("an app tools connection left before it was accepted");
            }
            Err(error) => {
                tracing::warn!("failed to accept an app tools connection: {error}");
                tokio::time::sleep(ACCEPT_PAUSE).await;
            }
        }
    }
}
