use serde::Deserialize;
use serde_json::{Map, Value};

use crate::protocol::message::RequestId;

pub const KEY: &str = "_meta";
pub const PROTOCOL_VERSION: &str = "io.modelcontextprotocol/protocolVersion";
pub const CLIENT_INFO: &str = "io.modelcontextprotocol/clientInfo";
pub const CLIENT_CAPABILITIES: &str = "io.modelcontextprotocol/clientCapabilities";
pub const SERVER_INFO: &str = "io.modelcontextprotocol/serverInfo";
pub const SUBSCRIPTION_ID: &str = "io.modelcontextprotocol/subscriptionId";
pub const LOG_LEVEL: &str = "io.modelcontextprotocol/logLevel";
pub const PROGRESS_TOKEN: &str = "progressToken";

#[must_use]
pub fn of(params: Option<&Value>) -> Option<&Map<String, Value>> {
    params?.get(KEY)?.as_object()
}

#[must_use]
pub fn protocol_version(params: Option<&Value>) -> Option<&str> {
    of(params)?.get(PROTOCOL_VERSION)?.as_str()
}

#[must_use]
pub fn progress_token(params: Option<&Value>) -> Option<RequestId> {
    RequestId::deserialize(of(params)?.get(PROGRESS_TOKEN)?).ok()
}

#[must_use]
pub fn with_entries<'a>(
    params: Option<Value>,
    entries: impl IntoIterator<Item = (&'a str, Value)>,
) -> Value {
    let mut params = match params {
        Some(Value::Object(params)) => params,
        _ => Map::new(),
    };
    let meta = params
        .entry(KEY)
        .or_insert_with(|| Value::Object(Map::new()));
    if !meta.is_object() {
        *meta = Value::Object(Map::new());
    }
    if let Value::Object(meta) = meta {
        for (key, value) in entries {
            meta.insert(key.to_owned(), value);
        }
    }
    Value::Object(params)
}
