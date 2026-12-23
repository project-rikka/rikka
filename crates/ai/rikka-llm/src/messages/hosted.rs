use std::collections::HashSet;

use serde_json::{Value, json};

use crate::content::Content;
use crate::hosted::Hosted;
use crate::hosted_part::{HostedOutcome, HostedPart, Source};
use crate::hosted_tool::HostedTool;
use crate::message::Message;
use crate::server_tool::ServerTool;
use crate::transport::text_of;

const WEB_SEARCH: &str = "web_search_20260318";
const WEB_FETCH: &str = "web_fetch_20260318";

const CALL: &str = "server_tool_use";
const ENCRYPTED_OUTPUT: &str = "encrypted output";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Caller {
    Direct,
    Code,
}

impl Caller {
    fn fetched_tokens(self) -> u32 {
        match self {
            Caller::Direct => 25_000,
            Caller::Code => 50_000,
        }
    }
}

#[derive(Debug)]
pub(super) struct Hosting {
    tools: Vec<ServerTool>,
    caller: Caller,
}

impl Hosting {
    pub(super) fn new(tools: Vec<ServerTool>, caller: Caller) -> Hosting {
        Hosting { tools, caller }
    }

    pub(super) fn is_empty(&self) -> bool {
        self.tools.is_empty()
    }

    pub(super) fn runs_code(&self) -> bool {
        self.caller == Caller::Code && !self.is_empty()
    }

    pub(super) fn declarations(&self) -> impl ExactSizeIterator<Item = Value> {
        self.tools.iter().map(|tool| self.declaration(*tool))
    }

    fn declaration(&self, tool: ServerTool) -> Value {
        let mut declared = match tool {
            ServerTool::WebSearch => json!({ "type": WEB_SEARCH, "name": tool.name() }),
            ServerTool::WebFetch => json!({
                "type": WEB_FETCH,
                "name": tool.name(),
                "max_content_tokens": self.caller.fetched_tokens(),
            }),
        };
        if self.caller == Caller::Direct {
            declared["allowed_callers"] = json!(["direct"]);
        }
        declared
    }
}

pub(super) struct Unfinished<'a> {
    calls: HashSet<&'a str>,
}

impl<'a> Unfinished<'a> {
    pub(super) fn new(messages: &'a [Message]) -> Unfinished<'a> {
        let parts = || {
            messages
                .iter()
                .flat_map(Message::content)
                .filter_map(Content::as_hosted)
                .map(Hosted::part)
        };
        let answered: HashSet<&str> = parts()
            .filter(|part| matches!(part, HostedPart::Result { .. }))
            .map(HostedPart::id)
            .collect();
        let calls = parts()
            .filter(|part| matches!(part, HostedPart::Call { .. }))
            .map(HostedPart::id)
            .filter(|id| !answered.contains(id))
            .collect();
        Unfinished { calls }
    }

    pub(super) fn is_in(&self, content: &[Content]) -> bool {
        content.iter().any(|block| self.holds(block))
    }

    pub(super) fn removed_from(&self, content: &[Content]) -> Vec<Content> {
        content
            .iter()
            .filter(|block| !self.holds(block))
            .cloned()
            .collect()
    }

    fn holds(&self, block: &Content) -> bool {
        block.as_hosted().map(Hosted::part).is_some_and(|part| {
            self.calls.contains(part.id())
                || part
                    .caller()
                    .is_some_and(|caller| self.calls.contains(caller))
        })
    }
}

pub(super) fn is_block(value: &Value) -> bool {
    let kind = text_of(value, "type");
    kind == CALL || answering_tool(kind).is_some()
}

pub(crate) fn part(block: &Value) -> Option<HostedPart> {
    let kind = text_of(block, "type");
    let caller = block["caller"]["tool_id"].as_str().map(str::to_owned);
    if kind == CALL {
        return Some(HostedPart::Call {
            id: text_of(block, "id").to_owned(),
            tool: HostedTool::from_name(text_of(block, "name"))?,
            input: block.get("input").cloned().unwrap_or(Value::Null),
            caller,
        });
    }

    let tool = answering_tool(kind)?;
    let content = &block["content"];
    let outcome = match tool {
        HostedTool::WebSearch => searched(content),
        HostedTool::WebFetch => fetched(content),
        HostedTool::CodeExecution
        | HostedTool::BashCodeExecution
        | HostedTool::TextEditorCodeExecution => ran(content),
    };
    Some(HostedPart::Result {
        id: text_of(block, "tool_use_id").to_owned(),
        tool,
        outcome,
        caller,
    })
}

fn answering_tool(kind: &str) -> Option<HostedTool> {
    kind.strip_suffix("_tool_result")
        .and_then(HostedTool::from_name)
}

fn searched(content: &Value) -> HostedOutcome {
    match content.as_array() {
        Some(results) => HostedOutcome::Found(
            results
                .iter()
                .filter(|result| result["type"] == "web_search_result")
                .map(|result| source(result, &result["title"], &result["page_age"]))
                .collect(),
        ),
        None => failed(content),
    }
}

fn fetched(content: &Value) -> HostedOutcome {
    match text_of(content, "type") {
        "web_fetch_result" => HostedOutcome::Fetched(source(
            content,
            &content["content"]["title"],
            &content["retrieved_at"],
        )),
        _ => failed(content),
    }
}

fn ran(content: &Value) -> HostedOutcome {
    let succeeded = |output: String| HostedOutcome::Ran {
        output,
        succeeded: true,
    };
    match text_of(content, "type") {
        "code_execution_result" | "bash_code_execution_result" => {
            exited(content, text_of(content, "stdout"))
        }
        "encrypted_code_execution_result" => exited(content, ENCRYPTED_OUTPUT),
        "text_editor_code_execution_view_result" => {
            succeeded(text_of(content, "content").to_owned())
        }
        "text_editor_code_execution_create_result" => succeeded(String::new()),
        "text_editor_code_execution_str_replace_result" => {
            let lines: Vec<&str> = content["lines"]
                .as_array()
                .into_iter()
                .flatten()
                .filter_map(Value::as_str)
                .collect();
            succeeded(lines.join("\n"))
        }
        _ => failed(content),
    }
}

fn exited(content: &Value, stdout: &str) -> HostedOutcome {
    let printed: Vec<&str> = [stdout, text_of(content, "stderr")]
        .into_iter()
        .map(str::trim_end)
        .filter(|text| !text.is_empty())
        .collect();
    HostedOutcome::Ran {
        output: printed.join("\n"),
        succeeded: content["return_code"] == 0,
    }
}

fn failed(content: &Value) -> HostedOutcome {
    HostedOutcome::Failed(text_of(content, "error_code").to_owned())
}

fn source(block: &Value, title: &Value, date: &Value) -> Source {
    Source::new(
        text_of(block, "url").to_owned(),
        present(title),
        present(date),
    )
}

fn present(value: &Value) -> Option<String> {
    value
        .as_str()
        .map(str::trim)
        .filter(|text| !text.is_empty())
        .map(str::to_owned)
}
