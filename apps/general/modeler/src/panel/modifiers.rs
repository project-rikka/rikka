use rikka_app::prelude::*;
use rikka_rk3d::{Document, Modifier, PartRef};
use rikka_widgets::row;
use serde_json::{Map, Value, json};

use crate::modeler::Modeler;

const FIELD: f32 = 96.0;
const CHOICE: f32 = 150.0;
const CENTIMETRE: f32 = 0.01;
const AXES: [&str; 3] = ["x", "y", "z"];
const COMBINATIONS: [&str; 3] = ["union", "difference", "intersection"];

/// How a number of a modifier is shown.
struct Measure {
    scale: f32,
    unit: Option<&'static str>,
    decimals: u8,
    range: std::ops::RangeInclusive<f32>,
}

fn measure(field: &str, kind: &str) -> Measure {
    let is_length = matches!(field, "thickness" | "width" | "distance" | "merge")
        || (field == "offset" && kind == "wrap");
    if is_length {
        return Measure {
            scale: CENTIMETRE,
            unit: Some("cm"),
            decimals: 3,
            range: if field == "thickness" || field == "offset" {
                -1000.0..=1000.0
            } else {
                0.0..=1000.0
            },
        };
    }
    let (unit, decimals, range) = match field {
        "angle" => (Some("°"), 1, 0.0..=180.0),
        "levels" => (None, 0, 1.0..=6.0),
        "segments" => (None, 0, 1.0..=100.0),
        "count" => (None, 0, 1.0..=1000.0),
        "offset" => (None, 2, -1.0..=1.0),
        _ => (None, 2, 0.0..=1.0),
    };
    Measure {
        scale: 1.0,
        unit,
        decimals,
        range,
    }
}

fn kind_label(kind: &str) -> Label {
    Label::from(rikka_i18n::translate(&format!("modeler.modifier.{kind}")).unwrap_or_default())
}

fn value_label(field: &str) -> Label {
    Label::from(rikka_i18n::translate(&format!("modeler.value.{field}")).unwrap_or_default())
}

impl Modeler {
    fn set_modifier(&mut self, place: &PartRef, modifier: &str, field: &str, value: Value) {
        let mut does = Map::new();
        does.insert(field.to_owned(), value);
        let fields = json!({ "part": place, "modifier": modifier, "does": does });
        self.step(&tr!("modeler.modifier.changed"), "modifier.set", fields);
    }

    fn add_modifier(&mut self, place: &PartRef, kind: &'static str, other: Option<&PartRef>) {
        let Some(document) = self.document() else {
            return;
        };
        let held = document
            .part(place)
            .and_then(|part| part.construction.as_ref());
        let is_taken = |name: &str| {
            held.is_some_and(|held| held.modifiers.iter().any(|one| one.key.as_str() == name))
        };
        let key = std::iter::once(kind.to_owned())
            .chain((2..).map(|number| format!("{kind}-{number}")))
            .find(|name| !is_taken(name))
            .unwrap_or_default();
        let mut does = json!({ "kind": kind });
        if let Some(other) = other {
            does["part"] = json!(other);
        }
        let name = kind_label(kind);
        let fields = json!({
            "part": place, "modifier": key, "name": name.as_str(), "does": does,
        });
        self.step(&name, "modifier.set", fields);
    }
}

fn number(place: &PartRef, modifier: &Modifier, kind: &str, field: &str, value: f64) -> Element {
    let shown = measure(field, kind);
    let (scale, is_whole) = (shown.scale, shown.decimals == 0);
    let (place, key, name) = (place.clone(), modifier.key.clone(), field.to_owned());
    let control = number_field(value as f32 / scale)
        .decimals(shown.decimals)
        .range(shown.range)
        .step(10f32.powi(-i32::from(shown.decimals.min(1))))
        .control_size(ControlSize::Small)
        .on_commit(move |modeler: &mut Modeler, value: f32| {
            let value = match is_whole {
                true => json!(value as u32),
                false => json!(value * scale),
            };
            modeler.set_modifier(&place, key.as_str(), &name, value);
        })
        .width(FIELD);
    match shown.unit {
        Some(unit) => control.unit(unit).any(),
        None => control.any(),
    }
}

fn toggle(place: &PartRef, modifier: &Modifier, field: &str, on: bool) -> Element {
    let (place, key, name) = (place.clone(), modifier.key.clone(), field.to_owned());
    switch(on)
        .control_size(ControlSize::Small)
        .on_toggle(move |modeler: &mut Modeler, on: bool| {
            modeler.set_modifier(&place, key.as_str(), &name, json!(on));
        })
        .any()
}

fn axes(place: &PartRef, modifier: &Modifier, field: &str, held: &Map<String, Value>) -> Element {
    let boxes = AXES.map(|axis| {
        let on = held.get(axis).and_then(Value::as_bool).unwrap_or(false);
        let (place, key, name) = (place.clone(), modifier.key.clone(), field.to_owned());
        let held = held.clone();
        checkbox(on)
            .label(text(axis.to_uppercase()).caption())
            .control_size(ControlSize::Small)
            .on_toggle(move |modeler: &mut Modeler, on: bool| {
                let mut axes = held.clone();
                axes.insert(axis.to_owned(), json!(on));
                modeler.set_modifier(&place, key.as_str(), &name, Value::Object(axes));
            })
            .any()
    });
    row_of(boxes).gap(Space::SNUG).any()
}

fn choice(
    place: &PartRef,
    modifier: &Modifier,
    field: &str,
    names: Vec<String>,
    labels: Vec<Label>,
    current: &str,
) -> Element {
    let at = names.iter().position(|name| name == current);
    let (place, key, name) = (place.clone(), modifier.key.clone(), field.to_owned());
    combo(at)
        .options(labels)
        .control_size(ControlSize::Small)
        .on_select(move |modeler: &mut Modeler, at: usize| {
            if let Some(chosen) = names.get(at) {
                modeler.set_modifier(&place, key.as_str(), &name, json!(chosen));
            }
        })
        .width(CHOICE)
        .any()
}

fn others(document: &Document, place: &PartRef) -> Vec<(PartRef, Label)> {
    document
        .parts()
        .filter(|(other, _)| other != place)
        .map(|(other, part)| (other, Label::from(part.definition.name.as_str())))
        .collect()
}

fn values(document: &Document, place: &PartRef, modifier: &Modifier) -> Vec<Element> {
    let Ok(Value::Object(fields)) = serde_json::to_value(&modifier.operation) else {
        return Vec::new();
    };
    let kind = fields
        .get("kind")
        .and_then(Value::as_str)
        .unwrap_or_default();
    let kind = kind.to_owned();
    fields
        .iter()
        .filter_map(|(field, value)| {
            let control = match value {
                Value::Number(value) => number(place, modifier, &kind, field, value.as_f64()?),
                Value::Bool(on) => toggle(place, modifier, field, *on),
                Value::Object(held) => axes(place, modifier, field, held),
                Value::String(current) if field == "how" => choice(
                    place,
                    modifier,
                    field,
                    COMBINATIONS.map(str::to_owned).to_vec(),
                    COMBINATIONS.map(value_label).to_vec(),
                    current,
                ),
                Value::String(current) if field == "part" => {
                    let (names, labels) = others(document, place)
                        .into_iter()
                        .map(|(other, label)| (other.to_string(), label))
                        .unzip();
                    choice(place, modifier, field, names, labels, current)
                }
                _ => return None,
            };
            let line = row! {
                text(value_label(field)).caption().muted().no_wrap();
                spacer().grow(1.0);
                control;
            }
            .gap(Space::SNUG)
            .align_items(Align::Center)
            .fill_width();
            Some(line.any())
        })
        .collect()
}

fn card_of(document: &Document, place: &PartRef, modifier: &Modifier) -> Element {
    let key = modifier.key.clone();
    let fields = json!({ "part": place, "modifier": key });
    let is_on = modifier.enabled;
    let act = |symbol: MaterialSymbol, label: Label, step: &'static str, fields: Value| {
        let name = label.clone();
        button(icon(symbol))
            .ghost()
            .small()
            .icon_only()
            .focusless()
            .on_press(move |modeler: &mut Modeler| modeler.step(&name, step, fields.clone()))
            .tooltip(label)
    };
    let mut switched = fields.clone();
    switched["enabled"] = json!(!is_on);
    let (symbol, label) = match is_on {
        true => (MaterialSymbol::VISIBILITY, tr!("modeler.modifier.off")),
        false => (MaterialSymbol::VISIBILITY_OFF, tr!("modeler.modifier.on")),
    };
    let head = row! {
        text(modifier.name.clone()).label().no_wrap().shrink(1.0);
        spacer().grow(1.0);
        act(symbol, label, "modifier.set", switched);
        act(MaterialSymbol::CHECK, tr!("modeler.modifier.apply"), "modifier.apply", fields.clone());
        act(MaterialSymbol::DELETE, tr!("modeler.modifier.remove"), "modifier.remove", fields);
    }
    .align_items(Align::Center)
    .fill_width();
    let mut lines = vec![head.any()];
    lines.extend(values(document, place, modifier));
    container(column_of(lines).gap(Space::TIGHT).fill_width())
        .padding(Space::SNUG)
        .radius(Corner::Panel)
        .background(palette().background)
        .fill_width()
        .any()
        .keyed(key.to_string())
}

/// The modifiers of the chosen part, the first at the top.
pub(crate) fn stack(modeler: &Modeler) -> impl View {
    let part = modeler
        .document()
        .zip(modeler.chosen.as_ref())
        .and_then(|(document, place)| Some((document, place, document.part(place)?)));
    let Some((document, place, part)) = part else {
        return status_page(MaterialSymbol::LAYERS, tr!("modeler.choose_part")).any();
    };
    let other = others(document, place).into_iter().next();
    let target = place.clone();
    let kinds = move || kinds(&target, other.as_ref().map(|(other, _)| other));
    let add = menu_button(text(tr!("modeler.modifier.add")), kinds).any();
    let held = part.construction.iter().flat_map(|held| &held.modifiers);
    let mut cards: Vec<Element> = held
        .map(|modifier| card_of(document, place, modifier))
        .collect();
    cards.insert(0, add);
    scrollable(
        column_of(cards)
            .gap(Space::SNUG)
            .padding(Space::SNUG)
            .fill_width(),
    )
    .fill()
    .any()
}

fn kinds(place: &PartRef, other: Option<&PartRef>) -> Vec<MenuItem> {
    let item = |kind: &'static str| {
        let needs_other = matches!(kind, "combine" | "wrap");
        let (place, other) = (place.clone(), other.cloned());
        menu_item(kind_label(kind))
            .enabled(!needs_other || other.is_some())
            .on_press(move |modeler: &mut Modeler| {
                modeler.add_modifier(&place, kind, other.as_ref().filter(|_| needs_other));
            })
    };
    modeler_edit::MODIFIERS.into_iter().map(item).collect()
}
