use crate::error::ManifestError;
use crate::value::{Object, Value};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CompatibilityTool {
    pub name: String,
    pub display_name: Option<String>,
}

impl CompatibilityTool {
    pub fn parse_list(text: &str) -> Result<Vec<CompatibilityTool>, ManifestError> {
        let root = text.parse::<Object>()?;
        let tools = root
            .object("compatibilitytools")
            .and_then(|tools| tools.object("compat_tools"))
            .ok_or(ManifestError::Missing("compat_tools"))?;
        tools
            .iter()
            .map(|entry| match &entry.value {
                Value::Object(tool) => Ok(CompatibilityTool {
                    name: entry.key.clone(),
                    display_name: tool.text("display_name").map(str::to_owned),
                }),
                Value::Text(text) => Err(ManifestError::Invalid {
                    key: "compat_tools",
                    value: text.clone(),
                }),
            })
            .collect()
    }
}
