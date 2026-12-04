use serde::Deserialize;

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Deserialize)]
pub struct SievePosition {
    #[serde(alias = "Line", default)]
    pub line: u32,
    #[serde(alias = "ch", alias = "Ch", alias = "Column", default)]
    pub column: u32,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Deserialize)]
pub struct SieveIssue {
    #[serde(alias = "Message", default)]
    pub message: String,
    #[serde(alias = "Severity", default)]
    pub severity: String,
    #[serde(alias = "From", default)]
    pub from: Option<SievePosition>,
    #[serde(alias = "To", default)]
    pub to: Option<SievePosition>,
}

impl SieveIssue {
    #[must_use]
    pub fn is_error(&self) -> bool {
        self.severity.is_empty() || self.severity.eq_ignore_ascii_case("error")
    }
}
