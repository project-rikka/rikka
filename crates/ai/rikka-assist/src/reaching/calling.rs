use std::future::Future;
use std::pin::Pin;
use std::sync::Arc;

use rikka_mcp::protocol::Tool;
use rikka_mcp::{Client, Failure};
use rikka_tool::{Answer, Function, Handler, Progress, Reply, ToolKit};
use serde_json::Value;

use super::Described;
use super::link::AppLink;

type Opened = Pin<Box<dyn Future<Output = Result<AppLink, String>> + Send>>;

/// How a tool call gets to its app, which it may have to open first.
#[derive(Clone)]
pub struct Opening(Arc<dyn Fn() -> Opened + Send + Sync>);

impl Opening {
    pub fn new<F>(open: impl Fn() -> F + Send + Sync + 'static) -> Opening
    where
        F: Future<Output = Result<AppLink, String>> + Send + 'static,
    {
        Opening(Arc::new(move || Box::pin(open())))
    }

    fn open(client: &Client) -> Opening {
        let link = AppLink::new(client.clone());
        Opening::new(move || std::future::ready(Ok(link.clone())))
    }
}

impl std::fmt::Debug for Opening {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.debug_struct("Opening").finish_non_exhaustive()
    }
}

pub(super) fn kit(described: &Described, client: &Client) -> ToolKit {
    let app = &described.app;
    let opening = Opening::open(client);
    ToolKit::new(&app.kit)
        .with_description(&app.about)
        .with_instructions(&described.instructions)
        .with_functions(
            described
                .tools
                .iter()
                .filter_map(|tool| function(&app.title, tool, &opening)),
        )
}

pub(crate) fn declaration(title: &str, tool: &Tool) -> Option<rikka_tool::Tool> {
    rikka_tool::Tool::from_schema(&tool.name, Value::Object(tool.input_schema.clone()))
        .description(tool.description.as_deref().unwrap_or_default())
        .build()
        .inspect_err(|error| {
            tracing::warn!("{title} offers invalid tool {}: {error}", tool.name);
        })
        .ok()
}

pub(crate) fn function(title: &str, tool: &Tool, opening: &Opening) -> Option<Function> {
    Some(Function::new(
        declaration(title, tool)?,
        Calling {
            opening: opening.clone(),
            tool: tool.name.clone(),
            title: title.to_owned(),
        },
    ))
}

struct Calling {
    opening: Opening,
    tool: String,
    title: String,
}

impl Handler for Calling {
    fn call(&self, input: Value) -> Answer {
        self.call_reporting(input, Progress::unfollowed())
    }

    fn call_reporting(&self, input: Value, progress: Progress) -> Answer {
        let opened = (self.opening.0)();
        let tool = self.tool.clone();
        let title = self.title.clone();
        Box::pin(async move { called(opened.await?.client(), tool, &title, input, progress).await })
    }
}

async fn called(
    client: &Client,
    tool: String,
    title: &str,
    input: Value,
    progress: Progress,
) -> Result<Reply, String> {
    match client.call_tool_reporting(tool, input, progress).await {
        Ok(result) => result.into_reply(),
        Err(Failure::Closed) => Err(format!("{title} closed before it answered")),
        Err(failure @ Failure::NotAnObject(_)) => Err(failure.to_string()),
        Err(failure) => Err(format!("{title} could not be reached: {failure}")),
    }
}
