use tokio::io::{AsyncRead, AsyncWrite};
use tokio::sync::mpsc;

use crate::client::link::{Arrival, Arrivals, Link, LinkError, Sending, arrivals};
use crate::protocol::Message;
use crate::stream::{MessageReader, Outbox, Received};

#[derive(Debug)]
pub struct StreamLink {
    outbox: Outbox,
}

impl StreamLink {
    pub fn new<R, W>(reader: R, writer: W) -> (StreamLink, Arrivals)
    where
        R: AsyncRead + Unpin + Send + 'static,
        W: AsyncWrite + Unpin + Send + 'static,
    {
        let (arriving, arrivals) = arrivals();
        tokio::spawn(read(MessageReader::new(reader), arriving));
        let link = StreamLink {
            outbox: Outbox::spawn(writer),
        };
        (link, arrivals)
    }
}

impl Link for StreamLink {
    fn send<'a>(&'a self, message: &'a Message) -> Sending<'a> {
        Box::pin(async move { self.outbox.send(message).await.map_err(LinkError::Io) })
    }
}

async fn read<R: AsyncRead + Unpin>(mut reader: MessageReader<R>, arriving: mpsc::Sender<Arrival>) {
    loop {
        match reader.next().await {
            Ok(Some(Received::Message(message))) => {
                if arriving.send(Arrival::Message(message)).await.is_err() {
                    return;
                }
            }
            Ok(Some(Received::Malformed(error))) => {
                tracing::debug!("skipping a line that is no MCP message: {}", error.message);
            }
            Ok(None) => return,
            Err(error) => {
                tracing::debug!("failed to read from an MCP server: {error}");
                return;
            }
        }
    }
}
