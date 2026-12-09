use rikka_sync::Mutex;
use std::collections::HashMap;
use std::sync::Arc;

use rikka_mcp::protocol::{Message, ParamHeader, Tool, method, param_headers};
use serde_json::Value;

#[derive(Clone, Debug, Default)]
pub(crate) struct ParamHeaders {
    mirrors: Arc<Mutex<HashMap<String, Vec<ParamHeader>>>>,
}

impl ParamHeaders {
    pub(crate) fn declare(&self, label: &str, tools: Vec<Tool>) -> Vec<Tool> {
        let mut mirrors = HashMap::new();
        let kept = tools
            .into_iter()
            .filter(|tool| match param_headers(&tool.input_schema) {
                Ok(found) => {
                    if !found.is_empty() {
                        mirrors.insert(tool.name.clone(), found);
                    }
                    true
                }
                Err(reason) => {
                    tracing::warn!(
                        "MCP server \"{label}\" offers tool \"{}\", left out: {reason}",
                        tool.name
                    );
                    false
                }
            })
            .collect();
        *self.mirrors.lock() = mirrors;
        kept
    }

    pub(crate) fn of(&self, message: &Message) -> Vec<(String, String)> {
        let Some(params) = message
            .params()
            .filter(|_| message.is_request(method::TOOLS_CALL))
        else {
            return Vec::new();
        };
        let (Some(tool), Some(arguments)) = (
            params.get("name").and_then(Value::as_str),
            params.get("arguments").and_then(Value::as_object),
        ) else {
            return Vec::new();
        };
        self.mirrors
            .lock()
            .get(tool)
            .map_or_else(Vec::new, |headers| {
                headers
                    .iter()
                    .filter_map(|header| Some((header.header_name(), header.value(arguments)?)))
                    .collect()
            })
    }
}
