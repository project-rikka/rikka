use serde::{Deserialize, Serialize};
use serde_json::Value;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Restyler {
    pub source: String,
    pub options: Value,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SetRestyler {
    pub restyler: Option<Restyler>,
}

events! {
    SetRestyler: "Rikka:Restyle:Set" => ForGecko;
}
