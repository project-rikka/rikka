use rikka_settings::{Key, Schema};

use crate::Preferences;

const MATCH_CASE: &str = "find-match-case";

impl Preferences {
    pub fn find_matches_case(&self) -> bool {
        self.observers.read();
        self.settings.borrow().get(MATCH_CASE)
    }

    pub fn set_find_matches_case(&self, on: bool) {
        self.put::<bool>(MATCH_CASE, on);
    }
}

pub(super) fn keys(schema: Schema) -> Schema {
    schema.key(Key::bool(MATCH_CASE, false).summary("Find in page matches letter case"))
}
