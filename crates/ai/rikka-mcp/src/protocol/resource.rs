use serde::{Deserialize, Serialize};

use crate::protocol::content::ResourceContents;
use crate::protocol::method;
use crate::protocol::page::Listable;

#[derive(Clone, Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Resource {
    pub uri: String,
    #[serde(default)]
    pub name: String,
    pub title: Option<String>,
    pub description: Option<String>,
    pub mime_type: Option<String>,
    pub size: Option<u64>,
}

#[derive(Clone, Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ResourceTemplate {
    pub uri_template: String,
    #[serde(default)]
    pub name: String,
    pub title: Option<String>,
    pub description: Option<String>,
    pub mime_type: Option<String>,
}

impl Listable for Resource {
    const METHOD: &'static str = method::RESOURCES_LIST;
    const ITEMS: &'static str = "resources";
}

impl Listable for ResourceTemplate {
    const METHOD: &'static str = method::RESOURCES_TEMPLATES_LIST;
    const ITEMS: &'static str = "resourceTemplates";
}

#[derive(Debug, Serialize)]
pub struct ReadResourceParams {
    pub uri: String,
}

#[derive(Debug, Deserialize)]
pub struct ReadResourceResult {
    #[serde(default)]
    pub contents: Vec<ResourceContents>,
}
