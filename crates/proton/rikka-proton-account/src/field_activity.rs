#[derive(Clone, Default, PartialEq, Eq)]
pub struct FieldActivity {
    pub(crate) focus_seconds: Vec<u64>,
    pub(crate) clicks: u32,
    pub(crate) copies: Vec<String>,
    pub(crate) pastes: Vec<String>,
    pub(crate) keys: Vec<String>,
}

impl FieldActivity {
    #[must_use]
    pub fn new() -> FieldActivity {
        FieldActivity::default()
    }
}

impl std::fmt::Debug for FieldActivity {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter
            .debug_struct("FieldActivity")
            .field("focus_seconds", &self.focus_seconds)
            .field("clicks", &self.clicks)
            .field("keys", &self.keys.len())
            .finish_non_exhaustive()
    }
}
