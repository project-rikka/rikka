use std::fmt;
use std::io;
use std::os::fd::OwnedFd;
use std::os::unix::net::{UnixListener, UnixStream};
use std::path::Path;

use rikka_activation::WaylandSocket;

use crate::display::DisplayHandle;
use crate::error::{Error, Result};
use crate::options::ClientOptions;

pub struct Listener {
    stop: Option<Box<dyn FnOnce()>>,
}

impl Listener {
    pub(crate) fn new(stop: impl FnOnce() + 'static) -> Self {
        Self {
            stop: Some(Box::new(stop)),
        }
    }
}

impl Drop for Listener {
    fn drop(&mut self) {
        if let Some(stop) = self.stop.take() {
            stop();
        }
    }
}

impl fmt::Debug for Listener {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("Listener")
            .field("accepting", &self.stop.is_some())
            .finish()
    }
}

#[derive(Debug)]
pub struct Socket {
    _listener: Listener,
    socket: WaylandSocket,
}

impl Socket {
    pub fn name(&self) -> &str {
        self.socket.name()
    }

    pub fn path(&self) -> &Path {
        self.socket.path()
    }
}

pub(crate) fn socket<S: 'static>(display: &DisplayHandle<S>, name: Option<&str>) -> Result<Socket> {
    let socket = match name {
        Some(name) => WaylandSocket::bind(name)?,
        None => WaylandSocket::bind_free()?,
    };
    serve(display, socket)
}

pub(crate) fn adopted<S: 'static>(display: &DisplayHandle<S>, socket: OwnedFd) -> Result<Socket> {
    serve(display, WaylandSocket::adopt(socket)?)
}

fn serve<S: 'static>(display: &DisplayHandle<S>, socket: WaylandSocket) -> Result<Socket> {
    let accepting = socket
        .listener()
        .try_clone()
        .map_err(Error::io("duplicating a listening socket"))?;
    Ok(Socket {
        _listener: display.accept_on(accepting, ClientOptions::new())?,
        socket,
    })
}

pub(crate) fn accept_all(listener: &UnixListener, mut admit: impl FnMut(UnixStream)) {
    loop {
        match listener.accept() {
            Ok((stream, _)) => admit(stream),
            Err(error) if error.kind() == io::ErrorKind::WouldBlock => break,
            Err(error) if error.kind() == io::ErrorKind::Interrupted => {}
            Err(error) => {
                tracing::warn!("failed to accept client: {error}");
                break;
            }
        }
    }
}
