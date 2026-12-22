use rikka_mcp::protocol::Tool;
use rikka_mcp::{Client, Failure};
use rikka_tool::{Answer, Function, Handler, Progress, Reply, ToolKit};
use serde_json::Value;

use super::Described;

pub(super) fn kit(described: &Described, client: &Client) -> ToolKit {
    let app = &described.app;
    ToolKit::new(&app.kit)
        .with_description(&app.about)
        .with_instructions(&described.instructions)
        .with_functions(
            described
                .tools
                .iter()
                .filter_map(|tool| function(&app.title, tool, client)),
        )
}

fn function(title: &str, tool: &Tool, client: &Client) -> Option<Function> {
    let declared =
        rikka_tool::Tool::from_schema(&tool.name, Value::Object(tool.input_schema.clone()))
            .description(tool.description.as_deref().unwrap_or_default())
            .build()
            .inspect_err(|error| {
                tracing::warn!("{title} offers invalid tool {}: {error}", tool.name);
            })
            .ok()?;

    Some(Function::new(
        declared,
        Calling {
            client: client.clone(),
            tool: tool.name.clone(),
            title: title.to_owned(),
        },
    ))
}

struct Calling {
    client: Client,
    tool: String,
    title: String,
}

impl Handler for Calling {
    fn call(&self, input: Value) -> Answer {
        self.call_reporting(input, Progress::unfollowed())
    }

    fn call_reporting(&self, input: Value, progress: Progress) -> Answer {
        let client = self.client.clone();
        let tool = self.tool.clone();
        let title = self.title.clone();
        Box::pin(async move { called(&client, tool, &title, input, progress).await })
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
