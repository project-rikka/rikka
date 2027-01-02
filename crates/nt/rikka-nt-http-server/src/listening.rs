use std::io;
use std::net::{Ipv4Addr, Ipv6Addr, TcpListener};
use std::sync::Arc;
use std::thread::{Builder, JoinHandle};

use rikka_nt_shared::Private;
use rustix::net::Shutdown;

use crate::connection::Connection;

#[derive(Debug)]
struct Ear {
    listener: Arc<TcpListener>,
    thread: Option<JoinHandle<()>>,
}

impl Ear {
    fn new(listener: TcpListener) -> io::Result<Self> {
        const NAME: &str = "rikka-nt-http";
        let listener = Arc::new(listener);
        let heard = listener.clone();
        let hear = move || {
            let _private = Private::enter();
            accept_all(&heard);
        };
        let thread = rikka_nt_shared::spawn(Builder::new().name(NAME.to_owned()), hear)?;
        Ok(Self {
            listener,
            thread: Some(thread),
        })
    }
}

impl Drop for Ear {
    fn drop(&mut self) {
        if let Err(error) = rustix::net::shutdown(&self.listener, Shutdown::Both) {
            tracing::warn!("failed to stop listening: {error}");
            return;
        }
        if self
            .thread
            .take()
            .is_some_and(|thread| thread.join().is_err())
        {
            tracing::warn!("listening ended with a panic");
        }
    }
}

fn accept_all(listener: &TcpListener) {
    loop {
        let served = listener
            .accept()
            .map(|(stream, remote)| Connection::serve(stream, remote));
        match served {
            Ok(Ok(())) => {}
            Ok(Err(error)) => tracing::warn!("failed to serve client: {error}"),
            Err(error) => match error.kind() {
                io::ErrorKind::InvalidInput => return,
                io::ErrorKind::ConnectionAborted | io::ErrorKind::Interrupted => {}
                _ => {
                    tracing::error!("failed to hear clients: {error}");
                    return;
                }
            },
        }
    }
}

fn listen(port: u16, is_local: bool) -> io::Result<Vec<Ear>> {
    let listeners = if is_local {
        let other = TcpListener::bind((Ipv6Addr::LOCALHOST, port));
        let lacks_other = |error: &io::Error| {
            matches!(
                error.kind(),
                io::ErrorKind::AddrNotAvailable | io::ErrorKind::Unsupported
            )
        };
        let first = TcpListener::bind((Ipv4Addr::LOCALHOST, port))?;
        match other {
            Err(error) if !lacks_other(&error) => return Err(error),
            other => std::iter::once(first).chain(other.ok()).collect(),
        }
    } else {
        let all = TcpListener::bind((Ipv6Addr::UNSPECIFIED, port));
        let all = all.or_else(|error| match error.kind() {
            io::ErrorKind::AddrInUse | io::ErrorKind::PermissionDenied => Err(error),
            _ => TcpListener::bind((Ipv4Addr::UNSPECIFIED, port)),
        });
        vec![all?]
    };
    listeners.into_iter().map(Ear::new).collect()
}

#[derive(Debug)]
pub(crate) struct Port {
    number: u16,
    is_local: bool,
    user_count: usize,
    ears: Vec<Ear>,
}

impl Port {
    pub(crate) fn open(number: u16, is_local: bool) -> io::Result<Self> {
        Ok(Self {
            number,
            is_local,
            user_count: 1,
            ears: listen(number, is_local)?,
        })
    }

    pub(crate) fn share(&mut self, is_local: bool) -> io::Result<()> {
        if self.is_local && !is_local {
            self.ears.clear();
            match listen(self.number, false) {
                Ok(ears) => {
                    self.ears = ears;
                    self.is_local = false;
                }
                Err(error) => {
                    self.ears = listen(self.number, true)?;
                    return Err(error);
                }
            }
        }
        self.user_count += 1;
        Ok(())
    }

    pub(crate) fn leave(&mut self) -> bool {
        self.user_count -= 1;
        self.user_count == 0
    }
}
