use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct ServerCapabilities {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tools: Option<Capability>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub prompts: Option<Capability>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub resources: Option<Capability>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub completions: Option<Map<String, Value>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub extensions: Option<Map<String, Value>>,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Capability {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub list_changed: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub subscribe: Option<bool>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct ClientCapabilities {
    #[serde(flatten)]
    pub declared: Map<String, Value>,
}

impl ServerCapabilities {
    #[must_use]
    pub fn offers_tools(&self) -> bool {
        self.tools.is_some()
    }

    #[must_use]
    pub fn offers_prompts(&self) -> bool {
        self.prompts.is_some()
    }

    #[must_use]
    pub fn offers_resources(&self) -> bool {
        self.resources.is_some()
    }

    #[must_use]
    pub fn offers_completions(&self) -> bool {
        self.completions.is_some()
    }
}

impl Capability {
    #[must_use]
    pub fn listing(changes: bool) -> Capability {
        Capability {
            list_changed: Some(changes),
            subscribe: None,
        }
    }

    #[must_use]
    pub fn announces_changes(self) -> bool {
        self.list_changed == Some(true)
    }
}
