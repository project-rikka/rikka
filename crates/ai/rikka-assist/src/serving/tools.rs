use std::sync::Arc;

use rikka_mcp::protocol::{CallToolResult, ErrorObject, Implementation, Tool};
use rikka_mcp::{ToolCall, Tools};
use rikka_tool::{Function, Progress, Reply};
use serde_json::{Map, Value};
use tokio::sync::watch;

use crate::catalog::{DOCUMENTS, WINDOWS, listed, local, taken_window};
use crate::documents::{Reading, read_all};
use crate::guide::GUIDE;
use crate::serving::Shared;

pub(crate) struct SeatTools {
    shared: Arc<Shared>,
}

impl SeatTools {
    pub(crate) fn new(shared: Arc<Shared>) -> SeatTools {
        SeatTools { shared }
    }
}

impl Tools for SeatTools {
    fn implementation(&self) -> Implementation {
        self.shared.offering().implementation()
    }

    fn instructions(&self) -> Option<String> {
        Some(self.shared.offering().instructions().to_owned())
    }

    fn list(&self) -> Vec<Tool> {
        let seats = self.shared.seats();
        seats.first().map_or_else(Vec::new, |seat| {
            listed(
                self.shared.offering(),
                seat.functions().iter().map(Function::tool),
            )
        })
    }

    fn call(
        &self,
        name: &str,
        mut arguments: Map<String, Value>,
        progress: Progress,
    ) -> Result<ToolCall, ErrorObject> {
        let unknown = || ErrorObject::invalid_params(format!("unknown tool: {name}"));
        let tool = local(self.shared.offering(), name).ok_or_else(unknown)?;
        if tool == GUIDE && !self.shared.offering().handbook().is_empty() {
            let read = self.shared.offering().handbook().read(&arguments);
            return Ok(Box::pin(async move { CallToolResult::from_answer(read) }));
        }
        if tool == DOCUMENTS {
            let windows = self.shared.seats().documents();
            return Ok(Box::pin(async move {
                CallToolResult::from_answer(told(windows).await)
            }));
        }
        let window = taken_window(&mut arguments);

        let seats = self.shared.seats();
        let offered = tool == WINDOWS
            || seats
                .first()
                .is_some_and(|seat| seat.function(tool).is_ok());
        if !offered {
            return Err(unknown());
        }
        if tool == WINDOWS {
            let listing = seats.listing();
            return Ok(Box::pin(async move {
                CallToolResult::from_answer(Ok(Reply::new(listing)))
            }));
        }
        let function = seats
            .select(window.as_deref())
            .and_then(|seat| seat.function(tool));
        drop(seats);

        Ok(Box::pin(async move {
            let answer = match function {
                Ok(function) => {
                    function
                        .call_reporting(Value::Object(arguments), progress)
                        .await
                }
                Err(reason) => Err(reason),
            };
            CallToolResult::from_answer(answer)
        }))
    }

    fn changes(&self) -> Option<watch::Receiver<()>> {
        Some(self.shared.changes())
    }
}

async fn told(windows: Result<Vec<Reading>, String>) -> Result<Reply, String> {
    let open = read_all(windows?).await?;
    serde_json::to_string(&open)
        .map(Reply::new)
        .map_err(|error| error.to_string())
}
