use rikka_assist_steps::kind::{choice, number, numbers, text, texts, triple};
use rikka_rk3d::TextureSlot;
use rikka_tool::{Schema, json};
use serde::Serialize;

pub(crate) fn names<T: Serialize>(values: &[T]) -> Vec<String> {
    values
        .iter()
        .filter_map(|value| {
            serde_json::to_value(value)
                .ok()?
                .as_str()
                .map(str::to_owned)
        })
        .collect()
}

pub(crate) fn part_slot() -> Schema {
    choice(rikka_model_core::PartSlot::ALL.map(rikka_model_core::PartSlot::id))
}

pub(crate) fn texture_slot() -> Schema {
    choice(names(TextureSlot::ALL))
}

pub(crate) fn wanted() -> Schema {
    Schema::raw(json!({ "type": ["string", "object", "array"] }))
}

pub(crate) fn places() -> Schema {
    Schema::array(triple())
}

pub(crate) fn number_or_triple() -> Schema {
    Schema::any_of([number(), triple()])
}

pub(crate) fn along() -> Schema {
    Schema::any_of([number(), Schema::array(number())])
}

pub(crate) fn number_map() -> Schema {
    rikka_assist_steps::kind::map(number())
}

pub(crate) fn text_or_texts() -> Schema {
    Schema::any_of([text(), texts()])
}

pub(crate) fn sight() -> Schema {
    let sides = modeler_edit::Side::NAMES.map(|(name, _)| name);
    let angles = Schema::object()
        .param("yaw", number())
        .optional("pitch", number())
        .closed();
    Schema::any_of([choice(sides), angles])
}

pub(crate) fn anchors() -> Schema {
    let anchor = Schema::object()
        .param("pixel", numbers(2))
        .param("at", triple())
        .closed();
    Schema::array(anchor)
}
