use rikka_llm::{Error, Result};
use serde_json::Value;

use crate::offered::Offered;

const LISTS: [&str; 2] = ["data", "models"];

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Listing {
    Models(Vec<Offered>),
    Unlisted,
}

impl Listing {
    #[must_use]
    pub fn models(&self) -> &[Offered] {
        match self {
            Listing::Models(models) => models,
            Listing::Unlisted => &[],
        }
    }
}

pub(crate) struct Page {
    pub(crate) models: Vec<Offered>,
    pub(crate) after: Option<String>,
}

pub(crate) fn read(body: &Value) -> Result<Page> {
    let entries = LISTS
        .iter()
        .find_map(|field| body.get(field).and_then(Value::as_array))
        .or_else(|| body.as_array())
        .ok_or_else(|| Error::Malformed("the model list is not a list".to_owned()))?;
    let more = body.get("has_more").and_then(Value::as_bool) == Some(true);
    let after = body
        .get("last_id")
        .and_then(Value::as_str)
        .filter(|last| more && !last.is_empty())
        .map(str::to_owned);
    Ok(Page {
        models: entries.iter().filter_map(Offered::read).collect(),
        after,
    })
}
