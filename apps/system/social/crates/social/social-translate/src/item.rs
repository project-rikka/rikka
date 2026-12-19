#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct Item {
    service: &'static str,
    kind: &'static str,
    id: String,
    private: bool,
}

impl Item {
    #[must_use]
    pub fn new(service: &'static str, kind: &'static str, id: impl ToString) -> Item {
        Item {
            service,
            kind,
            id: id.to_string(),
            private: false,
        }
    }

    #[must_use]
    pub fn private(self) -> Item {
        Item {
            private: true,
            ..self
        }
    }

    #[must_use]
    pub fn service(&self) -> &'static str {
        self.service
    }

    #[must_use]
    pub fn is_private(&self) -> bool {
        self.private
    }
}
