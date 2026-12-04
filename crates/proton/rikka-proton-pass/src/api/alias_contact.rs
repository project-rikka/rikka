use jiff::Timestamp;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "PascalCase")]
pub struct AliasContact {
    #[serde(rename = "ID")]
    pub id: i64,
    #[serde(default)]
    pub name: Option<String>,
    #[serde(default)]
    pub blocked: bool,
    #[serde(default)]
    pub reverse_alias: String,
    #[serde(default)]
    pub email: String,
    #[serde(default, with = "rikka_proton_api::unix_seconds")]
    pub create_time: Timestamp,
    #[serde(rename = "RepliedEmails", default)]
    pub replied: i64,
    #[serde(rename = "ForwardedEmails", default)]
    pub forwarded: i64,
    #[serde(default)]
    pub blocked_emails: i64,
}
