use jiff::Timestamp;
use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::vendor::Vendor;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Container {
    id: String,
    expires_at: i64,
}

impl Container {
    pub(crate) fn read(vendor: Vendor, container: Option<&Value>) -> Option<Container> {
        if vendor != Vendor::Anthropic {
            return None;
        }
        let container = container?;
        let id = container.get("id")?.as_str()?.to_owned();
        let expires_at = container
            .get("expires_at")
            .and_then(Value::as_str)
            .and_then(|moment| moment.parse::<Timestamp>().ok())
            .map_or(0, Timestamp::as_second);
        Some(Container { id, expires_at })
    }

    #[must_use]
    pub fn id(&self) -> &str {
        &self.id
    }

    pub(crate) fn is_live(&self) -> bool {
        Timestamp::now().as_second() < self.expires_at
    }
}
