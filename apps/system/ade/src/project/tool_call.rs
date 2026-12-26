use ade_chat::{CallKind, CallSummary, SummarizeCall};
use ade_mcp::ToolCall;
use ade_prompt::{AGENT, SKILL};
use ade_scope::strings::{collapse_whitespace, first_line};
use ade_thread::Call;
use ade_tools::{ASK, EDIT, TOOL_SEARCH, ToolAction, WRITE};
use rikka_assist::{Apps, UsedTool};
use rikka_format::truncate;
use rikka_llm::Value;
use rikka_ui::MaterialSymbol;

const GIST: usize = 200;

pub(crate) struct ToolCallLabels {
    apps: Apps,
}

impl ToolCallLabels {
    pub(crate) fn new(apps: Apps) -> ToolCallLabels {
        ToolCallLabels { apps }
    }
}

impl SummarizeCall for ToolCallLabels {
    fn summarize<'a>(&self, call: &'a Call) -> CallSummary<'a> {
        let deed = classify(call.tool(), call.input());
        if let Some(used) = self.apps.used_tool(call.tool()) {
            return applied(&used, call.input(), deed);
        }
        if let Some(called) = ToolCall::parse(call.tool(), call.input()) {
            return served(called, call.tool(), deed);
        }
        CallSummary {
            name: deed.name(call.tool()).to_owned(),
            symbol: symbol(&deed),
            kind: kind(&deed, call.tool()),
            gist: gist(&deed),
            pictures: matches!(deed, ToolAction::View { .. }),
            action: deed,
        }
    }

    fn stands_alone(&self, tool: &str) -> bool {
        matches!(ade_prompt::naming().stem(tool), Some(EDIT | WRITE | ASK))
    }
}

fn applied<'a>(used: &UsedTool, input: &Value, deed: ToolAction<'a>) -> CallSummary<'a> {
    CallSummary {
        name: format!("{} · {}", used.app(), used.tool()),
        symbol: MaterialSymbol::WIDGETS,
        kind: CallKind::Named(used.app().to_string()),
        gist: used.gist(input).map(|gist| shorten(&gist)),
        pictures: true,
        action: deed,
    }
}

fn served<'a>(called: ToolCall<'_>, tool: &str, deed: ToolAction<'a>) -> CallSummary<'a> {
    let (name, counted) = match called {
        ToolCall::Tool { server, tool } => (format!("{server} · {tool}"), server.to_string()),
        ToolCall::Managed { .. } | ToolCall::Resources { .. } => {
            let name = deed.name(tool).to_owned();
            (name.clone(), name)
        }
    };
    CallSummary {
        name,
        symbol: MaterialSymbol::EXTENSION,
        kind: CallKind::Named(counted),
        gist: called.gist().map(|gist| shorten(&gist)),
        pictures: false,
        action: deed,
    }
}

fn classify<'a>(tool: &str, input: &'a Value) -> ToolAction<'a> {
    ToolAction::classify(ade_prompt::naming(), tool, input)
}

fn symbol(deed: &ToolAction<'_>) -> MaterialSymbol {
    match deed {
        ToolAction::Tool { stem: AGENT, .. } => MaterialSymbol::HUB,
        ToolAction::Tool { stem: SKILL, .. } => MaterialSymbol::MENU_BOOK,
        other => ade_chat::symbol(other),
    }
}

fn kind(deed: &ToolAction<'_>, tool: &str) -> CallKind {
    match deed {
        ToolAction::Tool { stem: AGENT, .. } => CallKind::Agent,
        ToolAction::Tool { stem: SKILL, .. } => CallKind::Skill,
        _ if ade_prompt::naming().stem(tool) == Some(TOOL_SEARCH) => {
            CallKind::Named(tool.to_owned())
        }
        other => CallKind::of(other, tool),
    }
}

fn gist(deed: &ToolAction<'_>) -> Option<String> {
    match deed {
        ToolAction::Command { command } => first_line(command).map(shorten),
        ToolAction::Write { path, .. } | ToolAction::Edit { path } => Some(shorten(path)),
        ToolAction::Inspect { look, .. } => look.subject().map(shorten),
        ToolAction::View { path } => Some(shorten(path)),
        ToolAction::Search { query } => Some(shorten(query)),
        ToolAction::Tool { stem: AGENT, input } => labelled(input),
        ToolAction::Tool { stem: SKILL, input } => Some(shorten(string_field(input, "skill"))),
        ToolAction::Fetch { url } => Some(shorten(url)),
        ToolAction::Job { action, id } => Some(match id {
            Some(id) => format!("{action} {id}"),
            None => (*action).to_owned(),
        }),
        ToolAction::Action { action, text } => Some(match text {
            Some(text) => shorten(&format!("{action} {text}")),
            None => shorten(action),
        }),
        ToolAction::Operate(operation) => Some(shorten(&operation.to_string())),
        ToolAction::Ask { .. } | ToolAction::Tool { .. } | ToolAction::Unknown => None,
    }
}

fn labelled(input: &Value) -> Option<String> {
    let labels: Vec<&str> = input
        .get("tasks")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter_map(|task| task.get("label").and_then(Value::as_str))
        .filter(|label| !label.trim().is_empty())
        .collect();

    (!labels.is_empty()).then(|| shorten(&labels.join(", ")))
}

fn string_field<'a>(input: &'a Value, key: &str) -> &'a str {
    input.get(key).and_then(Value::as_str).unwrap_or_default()
}

fn shorten(text: &str) -> String {
    truncate(&collapse_whitespace(text), GIST).into_owned()
}
