mod reach;

use std::sync::Arc;

use rikka_mcp::protocol::{CallToolResult, ErrorObject, Implementation, Tool};
use rikka_mcp::{Server, ToolCall, Tools};
use rikka_tool::Progress;
use serde_json::{Map, Value};

use crate::catalog::{listed, local};
use crate::endpoint;
use crate::error::{Error, Result};
use crate::guide::GUIDE;
use crate::manifest::describing;
use crate::offering::Offering;
use reach::Reach;

pub(crate) const RELAY_FLAG: &str = "--mcp";

const RUNTIME_NAME: &str = "rikka-assist-relay";

/// Whether this launch only serves the kit's tools or describes them, without a window.
///
/// Ask this first in `main`: it also takes over the line of a host that started the program,
/// before another thread or child process can see it.
#[must_use]
pub fn launched_for_tools() -> bool {
    #[cfg(unix)]
    crate::hosting::claim();
    describing() || relaying()
}

fn relaying() -> bool {
    std::env::args_os()
        .nth(1)
        .is_some_and(|argument| argument == RELAY_FLAG)
}

pub(crate) struct Relay {
    tools: Arc<RelayTools>,
}

struct RelayTools {
    offering: Offering,
    listed: Vec<Tool>,
    reach: Arc<Reach>,
}

impl Relay {
    pub(crate) fn new(offering: Offering, declared: Vec<rikka_tool::Tool>) -> Result<Relay> {
        let folder = endpoint::folder().ok_or(Error::Sessionless)?;
        let listed = listed(&offering, &declared);
        let reach = Arc::new(Reach::new(offering.kit(), folder));
        Ok(Relay {
            tools: Arc::new(RelayTools {
                offering,
                listed,
                reach,
            }),
        })
    }

    pub(crate) fn serve_stdio(self) -> Result<()> {
        let working = endpoint::runtime(RUNTIME_NAME).map_err(Error::Unrelayed)?;
        let tools: Arc<dyn Tools> = self.tools;
        working
            .block_on(Server::new(tools).serve(tokio::io::stdin(), tokio::io::stdout()))
            .map_err(Error::Unrelayed)
    }
}

impl std::fmt::Debug for Relay {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter
            .debug_struct("Relay")
            .field("kit", &self.tools.offering.kit())
            .field("tools", &self.tools.listed.len())
            .finish()
    }
}

impl Tools for RelayTools {
    fn implementation(&self) -> Implementation {
        self.offering.implementation()
    }

    fn instructions(&self) -> Option<String> {
        Some(self.offering.instructions().to_owned())
    }

    fn list(&self) -> Vec<Tool> {
        self.listed.clone()
    }

    fn call(
        &self,
        name: &str,
        arguments: Map<String, Value>,
        progress: Progress,
    ) -> Result<ToolCall, ErrorObject> {
        if !self.listed.iter().any(|tool| tool.name == name) {
            return Err(ErrorObject::invalid_params(format!("unknown tool: {name}")));
        }
        if local(&self.offering, name) == Some(GUIDE) {
            let read = self.offering.handbook().read(&arguments);
            return Ok(Box::pin(async move { CallToolResult::from_answer(read) }));
        }
        let reach = Arc::clone(&self.reach);
        let name = name.to_owned();
        Ok(Box::pin(async move {
            match reach.client().await {
                Ok(client) => client
                    .call_tool_reporting(name, Value::Object(arguments), progress)
                    .await
                    .unwrap_or_else(|failure| {
                        CallToolResult::failed(format!(
                            "{} stopped answering: {failure}",
                            reach.kit()
                        ))
                    }),
                Err(reason) => CallToolResult::failed(reason),
            }
        }))
    }
}
