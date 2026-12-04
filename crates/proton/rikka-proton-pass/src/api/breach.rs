use jiff::Timestamp;
use rikka_proton_account::AddressId;
use rikka_proton_api::wire_enum;
use serde::Deserialize;

use crate::identifier::CustomEmailId;

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "PascalCase")]
pub struct BreachDomain {
    #[serde(default)]
    pub domain: String,
    #[serde(default, with = "rikka_proton_api::unix_seconds")]
    pub breach_time: Timestamp,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "PascalCase")]
pub struct MonitoredEmail {
    #[serde(rename = "AddressID", default)]
    pub address_id: Option<AddressId>,
    #[serde(rename = "CustomEmailID", default)]
    pub custom_email_id: Option<CustomEmailId>,
    #[serde(default)]
    pub email: String,
    #[serde(default)]
    pub breach_counter: i64,
    #[serde(default)]
    pub flags: i64,
    #[serde(default, with = "rikka_proton_api::unix_seconds::optional")]
    pub last_breach_time: Option<Timestamp>,
    #[serde(default, with = "rikka_proton_api::unix_seconds::optional")]
    pub last_check_time: Option<Timestamp>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "PascalCase")]
pub struct BreachSummary {
    #[serde(default)]
    pub emails_count: i64,
    #[serde(rename = "DomainsPeek", default)]
    pub domains: Vec<BreachDomain>,
    #[serde(default)]
    pub custom_emails: Vec<MonitoredEmail>,
    #[serde(default)]
    pub addresses: Vec<MonitoredEmail>,
    #[serde(default)]
    pub has_custom_domains: bool,
}

wire_enum! {
    pub enum BreachState: default Unread {
        Unread = 1,
        Read = 2,
        Resolved = 3,
    }
}

#[derive(Debug, Clone, Deserialize)]
pub struct BreachSource {
    #[serde(rename = "Domain", default)]
    pub domain: Option<String>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "PascalCase")]
pub struct ExposedData {
    #[serde(default)]
    pub code: String,
    #[serde(default)]
    pub name: String,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "PascalCase")]
pub struct Breach {
    #[serde(rename = "ID", default)]
    pub id: String,
    #[serde(default)]
    pub email: String,
    #[serde(rename = "ResolvedState", default)]
    pub state: BreachState,
    #[serde(default)]
    pub severity: f64,
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub published_at: Option<String>,
    #[serde(default)]
    pub source: Option<BreachSource>,
    #[serde(default)]
    pub size: Option<i64>,
    #[serde(rename = "ExposedData", default)]
    pub exposed: Vec<ExposedData>,
    #[serde(default)]
    pub password_last_chars: Option<String>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "PascalCase")]
pub struct EmailBreaches {
    #[serde(default)]
    pub count: i64,
    #[serde(default)]
    pub breaches: Vec<Breach>,
}
