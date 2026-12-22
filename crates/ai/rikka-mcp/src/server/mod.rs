mod connection;

use std::future::Future;
use std::pin::Pin;
use std::sync::Arc;

use rikka_tool::Progress;
use serde_json::{Map, Value};
use tokio::io::{AsyncRead, AsyncWrite};
use tokio::sync::watch;

use crate::protocol::{CallToolResult, ErrorObject, Implementation, Tool};
use crate::stream::Outbox;
use connection::Connection;

pub type ToolCall = Pin<Box<dyn Future<Output = CallToolResult> + Send>>;

pub trait Tools: Send + Sync + 'static {
    fn implementation(&self) -> Implementation;

    fn instructions(&self) -> Option<String>;

    fn list(&self) -> Vec<Tool>;

    /// Starts a call; what it tells `progress` reaches the client when it asked to follow.
    fn call(
        &self,
        name: &str,
        arguments: Map<String, Value>,
        progress: Progress,
    ) -> Result<ToolCall, ErrorObject>;

    fn changes(&self) -> Option<watch::Receiver<()>> {
        None
    }
}

#[derive(Clone)]
pub struct Server {
    tools: Arc<dyn Tools>,
}

impl Server {
    #[must_use]
    pub fn new(tools: Arc<dyn Tools>) -> Server {
        Server { tools }
    }

    pub async fn serve<R, W>(&self, reader: R, writer: W) -> std::io::Result<()>
    where
        R: AsyncRead + Unpin + Send,
        W: AsyncWrite + Unpin + Send + 'static,
    {
        Connection::serve(Arc::clone(&self.tools), reader, Outbox::spawn(writer)).await
    }
}

impl std::fmt::Debug for Server {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter
            .debug_struct("Server")
            .field("implementation", &self.tools.implementation())
            .finish_non_exhaustive()
    }
}
