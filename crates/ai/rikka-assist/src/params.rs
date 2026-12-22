use rikka_tool::Schema;

#[derive(Debug)]
pub(crate) struct Param {
    pub(crate) name: &'static str,
    pub(crate) schema: Schema,
    pub(crate) needed: bool,
}

/// The parameters of one tool; its prompt describes each of them by name.
#[derive(Debug, Default)]
pub struct Params {
    params: Vec<Param>,
}

impl Params {
    #[must_use]
    pub fn new() -> Params {
        Params::default()
    }

    #[must_use]
    pub fn needed(self, name: &'static str, schema: Schema) -> Params {
        self.with(name, schema, true)
    }

    #[must_use]
    pub fn optional(self, name: &'static str, schema: Schema) -> Params {
        self.with(name, schema, false)
    }

    fn with(mut self, name: &'static str, schema: Schema, needed: bool) -> Params {
        self.params.push(Param {
            name,
            schema,
            needed,
        });
        self
    }

    pub(crate) fn into_params(self) -> Vec<Param> {
        self.params
    }
}
