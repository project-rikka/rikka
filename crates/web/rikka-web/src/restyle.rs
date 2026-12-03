use std::sync::Arc;

use rikka_gecko_protocol::rikka::restyle::{self as wire, SetRestyler};
use serde::Serialize;
use serde_json::Value;

#[must_use]
#[derive(Clone, Debug, PartialEq)]
pub struct Restyler {
    source: Arc<str>,
    options: Value,
}

impl Restyler {
    pub fn new(source: impl Into<Arc<str>>) -> Restyler {
        Restyler {
            source: source.into(),
            options: Value::Null,
        }
    }

    pub fn with_options(mut self, options: &impl Serialize) -> serde_json::Result<Restyler> {
        self.options = serde_json::to_value(options)?;
        Ok(self)
    }

    pub(crate) fn wire(restyler: Option<&Restyler>) -> SetRestyler {
        SetRestyler {
            restyler: restyler.map(|restyler| wire::Restyler {
                source: restyler.source.as_ref().to_owned(),
                options: restyler.options.clone(),
            }),
        }
    }
}
