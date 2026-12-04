use jiff::Timestamp;
use rikka_proton_api::Outcome;
use serde::Deserialize;

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "PascalCase")]
pub struct UndoToken {
    #[serde(default)]
    pub token: String,
    #[serde(default, with = "rikka_proton_api::unix_seconds")]
    pub valid_until: Timestamp,
}

#[derive(Debug, Clone, Default)]
pub struct BatchOutcome {
    items: Vec<Outcome<String>>,
    undo: Vec<UndoToken>,
}

impl BatchOutcome {
    #[must_use]
    pub fn items(&self) -> &[Outcome<String>] {
        &self.items
    }

    pub fn failures(&self) -> impl Iterator<Item = &Outcome<String>> {
        self.items.iter().filter(|item| !item.is_ok())
    }

    #[must_use]
    pub fn is_complete(&self) -> bool {
        self.items.iter().all(Outcome::is_ok)
    }

    pub(crate) fn merge(&mut self, items: Vec<Outcome<String>>, undo: Option<UndoToken>) {
        self.items.extend(items);
        self.undo.extend(undo);
    }
}
