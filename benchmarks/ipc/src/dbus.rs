use std::os::unix::net::UnixStream;
use std::sync::mpsc;

use zbus::Connection;
use zbus::Guid;
use zbus::connection::Builder;

use crate::listening::Listening;
use crate::transport::Transport;

const PATH: &str = "/org/rikka/Bench";
const INTERFACE: &str = "org.rikka.Bench";

struct Echo;

#[zbus::interface(name = "org.rikka.Bench")]
impl Echo {
    fn echo(&self, text: String) -> String {
        text
    }
}

pub struct DBus {
    client: Connection,
    _server: Connection,
}

pub struct DBusServer {
    listening: Listening,
    accepted: mpsc::Receiver<Connection>,
}

impl Transport for DBus {
    const NAME: &'static str = "zbus";

    type Server = DBusServer;

    fn serve() -> DBusServer {
        let (handshaken, accepted) = mpsc::channel();
        let listening = Listening::start("dbus", move |stream| {
            let connection = zbus::block_on(async {
                Builder::unix_stream(stream)
                    .server(Guid::generate())?
                    .p2p()
                    .serve_at(PATH, Echo)?
                    .build()
                    .await
            })
            .expect("D-Bus server handshake should succeed");
            let _ = handshaken.send(connection);
        });
        DBusServer {
            listening,
            accepted,
        }
    }

    fn connect(server: &DBusServer) -> Self {
        let stream = UnixStream::connect(server.listening.path()).expect("listener should accept");
        let client = zbus::block_on(Builder::unix_stream(stream).p2p().build())
            .expect("D-Bus client handshake should succeed");
        let accepted = server
            .accepted
            .recv()
            .expect("server handshake should succeed");
        Self {
            client,
            _server: accepted,
        }
    }

    fn echo(&mut self, text: &str) -> String {
        zbus::block_on(self.client.call_method(
            None::<&str>,
            PATH,
            Some(INTERFACE),
            "Echo",
            &(text,),
        ))
        .expect("echo should answer")
            .body()
            .deserialize::<String>()
            .expect("echo should be a string")
    }

    fn echo_many(&mut self, text: &str, count: usize) -> usize {
        let connection = &self.client;
        zbus::block_on(async move {
            let calls = (0..count).map(|_| {
                async move {
                    connection
                        .call_method(None::<&str>, PATH, Some(INTERFACE), "Echo", &(text,))
                        .await
                        .expect("echo should answer")
                }
            });
            futures_util::future::join_all(calls).await.len()
        })
    }
}

impl std::fmt::Debug for DBusServer {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.debug_struct("DBusServer").finish_non_exhaustive()
    }
}

impl std::fmt::Debug for DBus {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.debug_struct("DBus").finish_non_exhaustive()
    }
}
