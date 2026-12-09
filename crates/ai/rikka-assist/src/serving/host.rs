use std::io;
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
        let folder = endpoint::folder().ok_or(Error::Sessionless)?;
        let (stop, stopped) = oneshot::channel();
        let (ready, readied) = mpsc::sync_channel(1);
        let thread = thread::Builder::new()
            .name("rikka-assist".to_owned())
            .spawn(move || serve(shared, &folder, stopped, &ready))?;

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
    folder: &std::path::Path,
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
    let listener = match working.block_on(async { Listener::bind(folder, &kit) }) {
        Ok(listener) => listener,
        Err(error) => {
            let _ = ready.send(Err(error));
            return;
        }
    };
    let _ = ready.send(Ok(()));

    let server = Server::new(Arc::new(SeatTools::new(shared)));
    working.block_on(async move {
        tokio::select! {
            () = accepting(&listener, &server) => {}
            _ = stopped => {}
        }
        drop(listener);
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
