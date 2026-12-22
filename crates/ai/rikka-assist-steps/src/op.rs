use rikka_tool::Schema;

/// One field of an operation: its name, its schema and, when the name does not
/// say it all, a few words.
#[derive(Clone, Copy, Debug)]
pub struct Field {
    name: &'static str,
    schema: fn() -> Schema,
    about: &'static str,
    needed: bool,
}

/// One operation a step can name, with the groups of fields it takes.
#[derive(Clone, Copy, Debug)]
pub struct Op {
    name: &'static str,
    about: &'static str,
    fields: &'static [&'static [Field]],
}

impl Field {
    #[must_use]
    pub const fn new(name: &'static str, schema: fn() -> Schema) -> Field {
        Field {
            name,
            schema,
            about: "",
            needed: false,
        }
    }

    #[must_use]
    pub const fn about(mut self, about: &'static str) -> Field {
        self.about = about;
        self
    }

    #[must_use]
    pub const fn needed(mut self) -> Field {
        self.needed = true;
        self
    }

    pub(crate) fn name(&self) -> &'static str {
        self.name
    }

    pub(crate) fn is_needed(&self) -> bool {
        self.needed
    }

    pub(crate) fn declared(&self, object: Schema) -> Schema {
        let schema = match self.about {
            "" => (self.schema)(),
            about => (self.schema)().describe(about),
        };
        match self.needed {
            true => object.param(self.name, schema),
            false => object.optional(self.name, schema),
        }
    }
}

impl Op {
    #[must_use]
    pub const fn new(
        name: &'static str,
        about: &'static str,
        fields: &'static [&'static [Field]],
    ) -> Op {
        Op {
            name,
            about,
            fields,
        }
    }

    #[must_use]
    pub fn name(&self) -> &'static str {
        self.name
    }

    pub(crate) fn about(&self) -> &'static str {
        self.about
    }

    pub(crate) fn fields(&self) -> impl Iterator<Item = &'static Field> {
        self.fields.iter().copied().flatten()
    }
}
