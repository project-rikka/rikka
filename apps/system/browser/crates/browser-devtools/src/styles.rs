use std::future::Future;

use serde::Deserialize;
use serde_json::{Value, json};

use crate::actor::ActorId;
use crate::client::Client;
use crate::error::Result;
use crate::front::{Front, LongString};

#[derive(Clone, Debug, PartialEq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AtRule {
    #[serde(rename = "type", default)]
    pub kind: String,
    #[serde(default)]
    pub condition_text: Option<String>,
    #[serde(default)]
    pub matches: Option<bool>,
    #[serde(default)]
    pub line: Option<u32>,
    #[serde(default)]
    pub column: Option<u32>,
    #[serde(default)]
    pub layer_name: Option<String>,
    #[serde(default)]
    pub support_text: Option<String>,
    #[serde(default)]
    pub container_name: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct StyleSheetForm {
    pub resource_id: String,
    #[serde(default)]
    pub disabled: bool,
    #[serde(default)]
    pub constructed: bool,
    #[serde(default)]
    pub file_name: Option<String>,
    #[serde(default)]
    pub href: Option<String>,
    #[serde(default)]
    pub is_new: bool,
    #[serde(default)]
    pub at_rules: Vec<AtRule>,
    #[serde(default)]
    pub node_href: Option<String>,
    #[serde(default)]
    pub rule_count: u32,
    #[serde(default, rename = "sourceMapURL")]
    pub source_map_url: Option<String>,
    #[serde(default)]
    pub style_sheet_index: i64,
    #[serde(default)]
    pub system: bool,
    #[serde(default)]
    pub title: Option<String>,
}

impl StyleSheetForm {
    #[must_use]
    pub fn from_resource(value: &Value) -> Option<StyleSheetForm> {
        let mut value = value.clone();
        if let Some(id) = crate::resources::resource_id(&value) {
            value["resourceId"] = Value::String(id);
        }
        serde_json::from_value(value).ok()
    }

    #[must_use]
    pub fn label(&self, inline_label: &str) -> String {
        if let Some(href) = self.href.as_deref().filter(|href| !href.is_empty()) {
            return href
                .rsplit('/')
                .find(|part| !part.is_empty())
                .unwrap_or(href)
                .to_owned();
        }
        if let Some(file) = &self.file_name {
            return file.rsplit('/').next().unwrap_or(file).to_owned();
        }
        format!("{inline_label} #{}", self.style_sheet_index + 1)
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct StyleSheets(Front);

impl StyleSheets {
    #[must_use]
    pub fn new(client: &Client, actor: ActorId) -> StyleSheets {
        StyleSheets(Front::new(client, actor))
    }

    pub fn text(
        &self,
        resource: &str,
    ) -> impl Future<Output = Result<String>> + Send + 'static + use<> {
        let reply =
            self.0
                .field::<LongString>("getText", json!({ "resourceId": resource }), "text");
        let client = self.0.client().clone();
        async move { reply.await?.fetch(&client).await }
    }

    pub fn update(
        &self,
        resource: &str,
        text: &str,
        transition: bool,
    ) -> impl Future<Output = Result<()>> + Send + 'static + use<> {
        self.0.done(
            "update",
            json!({ "resourceId": resource, "text": text, "transition": transition, "cause": null }),
        )
    }

    pub fn toggle_disabled(
        &self,
        resource: &str,
    ) -> impl Future<Output = Result<bool>> + Send + 'static + use<> {
        self.0.field(
            "toggleDisabled",
            json!({ "resourceId": resource }),
            "disabled",
        )
    }

    pub fn add(
        &self,
        text: &str,
        file_name: Option<&str>,
    ) -> impl Future<Output = Result<()>> + Send + 'static + use<> {
        self.0.done(
            "addStyleSheet",
            json!({ "text": text, "fileName": file_name }),
        )
    }
}
