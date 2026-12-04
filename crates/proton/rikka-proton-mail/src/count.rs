use serde::{Deserialize, Serialize};

use crate::identifier::LabelId;

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "PascalCase")]
pub struct LabelCount {
    #[serde(rename = "LabelID", default)]
    pub label_id: LabelId,
    #[serde(default)]
    pub total: i64,
    #[serde(default)]
    pub unread: i64,
}
