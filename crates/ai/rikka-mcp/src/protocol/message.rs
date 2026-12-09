use serde::ser::SerializeMap;
use serde::{Deserialize, Deserializer, Serialize, Serializer};
use serde_json::{Value, json};

use crate::protocol::revision::Revision;

const JSONRPC: &str = "2.0";

pub const PARSE_ERROR: i64 = -32700;
pub const INVALID_REQUEST: i64 = -32600;
pub const METHOD_NOT_FOUND: i64 = -32601;
pub const INVALID_PARAMS: i64 = -32602;
pub const INTERNAL_ERROR: i64 = -32603;
pub const HEADER_MISMATCH: i64 = -32020;
pub const MISSING_REQUIRED_CLIENT_CAPABILITY: i64 = -32021;
pub const UNSUPPORTED_PROTOCOL_VERSION: i64 = -32022;

#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(untagged)]
pub enum RequestId {
    Number(i64),
    Text(String),
}

#[derive(Clone, Debug, PartialEq)]
pub enum Message {
    Request {
        id: RequestId,
        method: String,
        params: Option<Value>,
    },
    Notification {
        method: String,
        params: Option<Value>,
    },
    Response {
        id: Option<RequestId>,
        outcome: Result<Value, ErrorObject>,
    },
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ErrorObject {
    pub code: i64,
    #[serde(default)]
    pub message: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub data: Option<Value>,
}

impl Message {
    #[must_use]
    pub fn request(id: RequestId, method: &str, params: Option<Value>) -> Message {
        Message::Request {
            id,
            method: method.to_owned(),
            params,
        }
    }

    #[must_use]
    pub fn notification(method: &str, params: Option<Value>) -> Message {
        Message::Notification {
            method: method.to_owned(),
            params,
        }
    }

    #[must_use]
    pub fn answer(id: RequestId, outcome: Result<Value, ErrorObject>) -> Message {
        Message::Response {
            id: Some(id),
            outcome,
        }
    }

    #[must_use]
    pub fn method(&self) -> Option<&str> {
        match self {
            Message::Request { method, .. } | Message::Notification { method, .. } => Some(method),
            Message::Response { .. } => None,
        }
    }

    #[must_use]
    pub fn params(&self) -> Option<&Value> {
        match self {
            Message::Request { params, .. } | Message::Notification { params, .. } => {
                params.as_ref()
            }
            Message::Response { .. } => None,
        }
    }

    #[must_use]
    pub fn is_request(&self, named: &str) -> bool {
        matches!(self, Message::Request { method, .. } if method == named)
    }

    #[must_use]
    pub fn request_id(&self) -> Option<&RequestId> {
        match self {
            Message::Request { id, .. } => Some(id),
            _ => None,
        }
    }

    #[must_use]
    pub fn answers(&self, request: &RequestId) -> bool {
        matches!(self, Message::Response { id: Some(id), .. } if id == request)
    }
}

impl ErrorObject {
    #[must_use]
    pub fn new(code: i64, message: impl Into<String>) -> ErrorObject {
        ErrorObject {
            code,
            message: message.into(),
            data: None,
        }
    }

    #[must_use]
    pub fn with_data(mut self, data: Value) -> ErrorObject {
        self.data = Some(data);
        self
    }

    #[must_use]
    pub fn parse_error(detail: impl std::fmt::Display) -> ErrorObject {
        ErrorObject::new(PARSE_ERROR, format!("parse error: {detail}"))
    }

    #[must_use]
    pub fn invalid_request(detail: impl std::fmt::Display) -> ErrorObject {
        ErrorObject::new(INVALID_REQUEST, format!("invalid request: {detail}"))
    }

    #[must_use]
    pub fn method_not_found(method: &str) -> ErrorObject {
        ErrorObject::new(METHOD_NOT_FOUND, format!("method not found: {method}"))
    }

    #[must_use]
    pub fn invalid_params(detail: impl std::fmt::Display) -> ErrorObject {
        ErrorObject::new(INVALID_PARAMS, format!("invalid params: {detail}"))
    }

    #[must_use]
    pub fn internal(detail: impl std::fmt::Display) -> ErrorObject {
        ErrorObject::new(INTERNAL_ERROR, format!("internal error: {detail}"))
    }

    #[must_use]
    pub fn unsupported_version(requested: &str, supported: &[Revision]) -> ErrorObject {
        let supported: Vec<&str> = supported.iter().map(|revision| revision.as_str()).collect();
        ErrorObject::new(
            UNSUPPORTED_PROTOCOL_VERSION,
            format!(
                "unsupported protocol version {requested}; supported: {}",
                supported.join(", ")
            ),
        )
        .with_data(json!({ "supported": supported, "requested": requested }))
    }

    #[must_use]
    pub fn is_method_not_found(&self) -> bool {
        self.code == METHOD_NOT_FOUND
    }

    #[must_use]
    pub fn is_modern(&self) -> bool {
        matches!(
            self.code,
            HEADER_MISMATCH | MISSING_REQUIRED_CLIENT_CAPABILITY | UNSUPPORTED_PROTOCOL_VERSION
        )
    }

    #[must_use]
    pub fn supported_versions(&self) -> Vec<String> {
        self.data
            .as_ref()
            .and_then(|data| data.get("supported"))
            .and_then(Value::as_array)
            .map(|supported| {
                supported
                    .iter()
                    .filter_map(Value::as_str)
                    .map(str::to_owned)
                    .collect()
            })
            .unwrap_or_default()
    }
}

impl Serialize for Message {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        let mut frame = serializer.serialize_map(None)?;
        frame.serialize_entry("jsonrpc", JSONRPC)?;
        match self {
            Message::Request { id, method, params } => {
                frame.serialize_entry("id", id)?;
                frame.serialize_entry("method", method)?;
                if let Some(params) = params {
                    frame.serialize_entry("params", params)?;
                }
            }
            Message::Notification { method, params } => {
                frame.serialize_entry("method", method)?;
                if let Some(params) = params {
                    frame.serialize_entry("params", params)?;
                }
            }
            Message::Response { id, outcome } => {
                frame.serialize_entry("id", id)?;
                match outcome {
                    Ok(result) => frame.serialize_entry("result", result)?,
                    Err(error) => frame.serialize_entry("error", error)?,
                }
            }
        }
        frame.end()
    }
}

impl<'de> Deserialize<'de> for Message {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Message, D::Error> {
        let frame = Frame::deserialize(deserializer)?;
        Message::try_from(frame).map_err(serde::de::Error::custom)
    }
}

#[derive(Deserialize)]
struct Frame {
    #[serde(default)]
    id: Option<RequestId>,
    #[serde(default)]
    method: Option<String>,
    #[serde(default)]
    params: Option<Value>,
    #[serde(default, deserialize_with = "present")]
    result: Option<Value>,
    #[serde(default)]
    error: Option<ErrorObject>,
}

fn present<'de, D: Deserializer<'de>>(deserializer: D) -> Result<Option<Value>, D::Error> {
    Value::deserialize(deserializer).map(Some)
}

impl TryFrom<Frame> for Message {
    type Error = &'static str;

    fn try_from(frame: Frame) -> Result<Message, &'static str> {
        match (frame.method, frame.id, frame.result, frame.error) {
            (Some(method), Some(id), _, _) => Ok(Message::Request {
                id,
                method,
                params: frame.params,
            }),
            (Some(method), None, _, _) => Ok(Message::Notification {
                method,
                params: frame.params,
            }),
            (None, id, _, Some(error)) => Ok(Message::Response {
                id,
                outcome: Err(error),
            }),
            (None, Some(id), Some(result), None) => Ok(Message::Response {
                id: Some(id),
                outcome: Ok(result),
            }),
            _ => Err("neither a request, a notification nor an answer to a request"),
        }
    }
}
