use rikka_proton_api::Outcome;

#[derive(Debug, Clone, Default)]
pub struct BatchOutcome {
    items: Vec<Outcome<String>>,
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

    pub(crate) fn merge(&mut self, items: Vec<Outcome<String>>) {
        self.items.extend(items);
    }
}
