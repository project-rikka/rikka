use rikka_sync::Mutex;
use std::sync::Arc;
use std::time::Duration;

use rikka_mcp::protocol::{CallToolResult, ErrorObject, Implementation, Tool};
use rikka_mcp::{Client, Notes, Server, StreamLink, ToolCall, Tools};
use rikka_tool::{Advance, Progress, Reply};
use serde_json::{Map, Value, json};
use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader, DuplexStream, ReadHalf, WriteHalf};
use tokio::sync::{oneshot, watch};

pub(crate) const PATIENCE: Duration = Duration::from_secs(10);

const PIPE: usize = 1 << 20;

pub(crate) struct Fixture {
    changes: watch::Sender<()>,
    stopped: Mutex<Option<oneshot::Sender<()>>>,
}

struct Stopped(Option<oneshot::Sender<()>>);

impl Drop for Stopped {
    fn drop(&mut self) {
        if let Some(stopped) = self.0.take() {
            let _ = stopped.send(());
        }
    }
}

impl Fixture {
    pub(crate) fn new() -> (Arc<Fixture>, oneshot::Receiver<()>) {
        let (stopped, abandoned) = oneshot::channel();
        let fixture = Fixture {
            changes: watch::channel(()).0,
            stopped: Mutex::new(Some(stopped)),
        };
        (Arc::new(fixture), abandoned)
    }

    pub(crate) fn change(&self) {
        self.changes.send_replace(());
    }
}

impl Tools for Fixture {
    fn implementation(&self) -> Implementation {
        Implementation::new("fixture", "1.0").with_title("Fixture")
    }

    fn instructions(&self) -> Option<String> {
        Some(String::from("Say things back."))
    }

    fn list(&self) -> Vec<Tool> {
        ["say", "wait"]
            .into_iter()
            .map(|name| Tool {
                name: name.to_owned(),
                description: Some(format!("Does {name}")),
                input_schema: json!({ "type": "object" })
                    .as_object()
                    .cloned()
                    .unwrap_or_default(),
                ..Tool::default()
            })
            .collect()
    }

    fn call(
        &self,
        name: &str,
        arguments: Map<String, Value>,
        progress: Progress,
    ) -> Result<ToolCall, ErrorObject> {
        match name {
            "climb" => Ok(Box::pin(async move {
                progress.report(Advance::new(1.0, 2.0).with_message("halfway"));
                CallToolResult::from_answer(Ok(Reply::new("climbed")))
            })),
            "say" => {
                let text = arguments
                    .get("text")
                    .and_then(Value::as_str)
                    .unwrap_or("nothing")
                    .to_owned();
                Ok(Box::pin(async move {
                    CallToolResult::from_answer(Ok(Reply::new(format!("said {text}"))))
                }))
            }
            "wait" => {
                let guard = Stopped(self.stopped.lock().take());
                Ok(Box::pin(async move {
                    std::future::pending::<()>().await;
                    drop(guard);
                    CallToolResult::default()
                }))
            }
            unknown => Err(ErrorObject::invalid_params(format!(
                "unknown tool {unknown}"
            ))),
        }
    }

    fn changes(&self) -> Option<watch::Receiver<()>> {
        Some(self.changes.subscribe())
    }
}

pub(crate) fn serve(tools: Arc<dyn Tools>) -> DuplexStream {
    let (near, far) = tokio::io::duplex(PIPE);
    let server = Server::new(tools);
    let (reader, writer) = tokio::io::split(far);
    tokio::spawn(async move { server.serve(reader, writer).await });
    near
}

pub(crate) fn client(stream: DuplexStream) -> (Client, Notes) {
    let (reader, writer) = tokio::io::split(stream);
    let (link, arrivals) = StreamLink::new(reader, writer);
    Client::open(link, arrivals, Implementation::new("tester", "1.0"))
}

pub(crate) struct Raw {
    reader: BufReader<ReadHalf<DuplexStream>>,
    writer: WriteHalf<DuplexStream>,
}

impl Raw {
    pub(crate) fn new(stream: DuplexStream) -> Raw {
        let (reader, writer) = tokio::io::split(stream);
        Raw {
            reader: BufReader::new(reader),
            writer,
        }
    }

    pub(crate) async fn send(&mut self, message: Value) {
        let mut line = message.to_string();
        line.push('\n');
        self.writer
            .write_all(line.as_bytes())
            .await
            .expect("the line should be written");
    }

    pub(crate) async fn next(&mut self) -> Value {
        let mut line = String::new();
        tokio::time::timeout(PATIENCE, self.reader.read_line(&mut line))
            .await
            .expect("a message should arrive")
            .expect("the line should be read");
        serde_json::from_str(&line).expect("the line should be JSON")
    }

    pub(crate) async fn ask(&mut self, message: Value) -> Value {
        self.send(message).await;
        self.next().await
    }
}

pub(crate) fn modern_meta() -> Value {
    json!({
        "io.modelcontextprotocol/protocolVersion": "2026-07-28",
        "io.modelcontextprotocol/clientCapabilities": {},
    })
}
