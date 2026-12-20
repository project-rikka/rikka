use std::io;

use serde_json::error::Category;
use tokio::io::{AsyncBufReadExt, AsyncRead, AsyncWrite, AsyncWriteExt, BufReader};
use tokio::sync::{mpsc, oneshot};

use crate::protocol::{ErrorObject, Message};

const LONGEST_MESSAGE: usize = 64 << 20;
const KEPT_LINE_CAPACITY: usize = 1 << 20;

pub(crate) enum Received {
    Message(Message),
    Malformed(ErrorObject),
}

pub(crate) struct MessageReader<R> {
    reader: BufReader<R>,
    line: Vec<u8>,
    line_complete: bool,
}

impl<R: AsyncRead + Unpin> MessageReader<R> {
    pub(crate) fn new(reader: R) -> MessageReader<R> {
        MessageReader {
            reader: BufReader::new(reader),
            line: Vec::new(),
            line_complete: false,
        }
    }

    pub(crate) async fn next(&mut self) -> io::Result<Option<Received>> {
        loop {
            let Some(line) = self.next_line().await? else {
                return Ok(None);
            };
            let line = line.trim_ascii();
            if line.is_empty() {
                continue;
            }
            return Ok(Some(match serde_json::from_slice(line) {
                Ok(message) => Received::Message(message),
                Err(error) if error.classify() == Category::Data => {
                    Received::Malformed(ErrorObject::invalid_request(error))
                }
                Err(error) => Received::Malformed(ErrorObject::parse_error(error)),
            }));
        }
    }

    async fn next_line(&mut self) -> io::Result<Option<&[u8]>> {
        if std::mem::take(&mut self.line_complete) {
            self.line.clear();
            self.line.shrink_to(KEPT_LINE_CAPACITY);
        }
        loop {
            let available = self.reader.fill_buf().await?;
            if available.is_empty() {
                self.line_complete = true;
                return Ok((!self.line.is_empty()).then_some(self.line.as_slice()));
            }
            let (taken, ended) = match available.iter().position(|byte| *byte == b'\n') {
                Some(end) => (end, true),
                None => (available.len(), false),
            };
            if self.line.len() + taken > LONGEST_MESSAGE {
                return Err(io::Error::new(
                    io::ErrorKind::InvalidData,
                    format!("a message is longer than {LONGEST_MESSAGE} bytes"),
                ));
            }
            self.line.extend_from_slice(&available[..taken]);
            self.reader.consume(taken + usize::from(ended));
            if ended {
                self.line_complete = true;
                return Ok(Some(self.line.as_slice()));
            }
        }
    }
}

type Written = oneshot::Sender<io::Result<()>>;

#[derive(Clone, Debug)]
pub(crate) struct Outbox {
    lines: mpsc::UnboundedSender<(Vec<u8>, Option<Written>)>,
}

impl Outbox {
    pub(crate) fn spawn<W: AsyncWrite + Unpin + Send + 'static>(mut writer: W) -> Outbox {
        let (lines, mut queued) = mpsc::unbounded_channel::<(Vec<u8>, Option<Written>)>();
        tokio::spawn(async move {
            while let Some((line, written)) = queued.recv().await {
                let outcome = write_line(&mut writer, &line).await;
                let failed = outcome.is_err();
                match written {
                    Some(written) => {
                        let _ = written.send(outcome);
                    }
                    None => {
                        if let Err(error) = outcome {
                            tracing::debug!("failed to write an MCP message: {error}");
                        }
                    }
                }
                if failed {
                    return;
                }
            }
        });
        Outbox { lines }
    }

    pub(crate) async fn send(&self, message: &Message) -> io::Result<()> {
        let line = encoded(message)?;
        let (written, done) = oneshot::channel();
        self.lines
            .send((line, Some(written)))
            .map_err(|_| closed())?;
        done.await.map_err(|_| closed())?
    }

    pub(crate) fn post(&self, message: &Message) {
        match encoded(message) {
            Ok(line) => {
                if self.lines.send((line, None)).is_err() {
                    tracing::debug!("dropping an MCP message for a closed stream");
                }
            }
            Err(error) => tracing::warn!("failed to encode an MCP message: {error}"),
        }
    }
}

fn encoded(message: &Message) -> io::Result<Vec<u8>> {
    let mut line = serde_json::to_vec(message).map_err(io::Error::other)?;
    line.push(b'\n');
    Ok(line)
}

async fn write_line<W: AsyncWrite + Unpin>(writer: &mut W, line: &[u8]) -> io::Result<()> {
    writer.write_all(line).await?;
    writer.flush().await
}

fn closed() -> io::Error {
    io::Error::new(io::ErrorKind::BrokenPipe, "the stream is closed")
}
