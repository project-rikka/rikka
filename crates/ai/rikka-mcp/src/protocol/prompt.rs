use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};

use crate::protocol::content::ContentBlock;
use crate::protocol::method;
use crate::protocol::page::Listable;

#[derive(Clone, Debug, Deserialize)]
pub struct Prompt {
    pub name: String,
    pub title: Option<String>,
    pub description: Option<String>,
    pub arguments: Option<Vec<PromptArgument>>,
}

#[derive(Clone, Debug, Deserialize)]
pub struct PromptArgument {
    pub name: String,
    pub title: Option<String>,
    pub description: Option<String>,
    pub required: Option<bool>,
}

impl Listable for Prompt {
    const METHOD: &'static str = method::PROMPTS_LIST;
    const ITEMS: &'static str = "prompts";
}

#[derive(Debug, Serialize)]
pub struct GetPromptParams {
    pub name: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub arguments: Option<Map<String, Value>>,
}

#[derive(Debug, Deserialize)]
pub struct GetPromptResult {
    pub description: Option<String>,
    #[serde(default)]
    pub messages: Vec<PromptMessage>,
}

#[derive(Debug, Deserialize)]
pub struct PromptMessage {
    pub content: ContentBlock,
}
