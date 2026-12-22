//! The schemas step fields share.

use rikka_tool::{Schema, json};

#[must_use]
pub fn text() -> Schema {
    Schema::string()
}

#[must_use]
pub fn number() -> Schema {
    Schema::number()
}

#[must_use]
pub fn integer() -> Schema {
    Schema::integer()
}

#[must_use]
pub fn flag() -> Schema {
    Schema::boolean()
}

#[must_use]
pub fn object() -> Schema {
    Schema::raw(json!({ "type": "object" }))
}

#[must_use]
pub fn numbers(count: usize) -> Schema {
    Schema::raw(json!({
        "type": "array",
        "items": { "type": "number" },
        "minItems": count,
        "maxItems": count,
    }))
}

#[must_use]
pub fn pair() -> Schema {
    numbers(2)
}

#[must_use]
pub fn triple() -> Schema {
    numbers(3)
}

#[must_use]
pub fn rect() -> Schema {
    numbers(4)
}

#[must_use]
pub fn points() -> Schema {
    Schema::array(pair())
}

#[must_use]
pub fn integers() -> Schema {
    Schema::array(integer())
}

#[must_use]
pub fn texts() -> Schema {
    Schema::array(text())
}

#[must_use]
pub fn text_or_integer() -> Schema {
    Schema::raw(json!({ "type": ["string", "integer"] }))
}

/// An object whose names are free and whose values all follow `values`.
#[must_use]
pub fn map(values: Schema) -> Schema {
    Schema::raw(json!({
        "type": "object",
        "additionalProperties": values.into_value(),
    }))
}

#[must_use]
pub fn choice(names: impl IntoIterator<Item = impl Into<String>>) -> Schema {
    Schema::string().enumerate(names.into_iter().map(Into::into).collect::<Vec<String>>())
}
