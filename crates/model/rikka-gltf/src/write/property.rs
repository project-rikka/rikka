use rikka_model_core::{Curve, Interpolation, NodeId, Property, PropertyValue, Switches};
use serde_json::{Map, Value, json};

pub(crate) const VISIBILITY: &str = "KHR_node_visibility";

pub(crate) const POINTER: &str = "KHR_animation_pointer";

pub(crate) const ANIMATED_PROPERTIES: &str = "properties";

pub(crate) fn extras(properties: &[Property]) -> Option<Value> {
    let entries: Map<String, Value> = properties
        .iter()
        .map(|property| (property.name.clone(), value(&property.value)))
        .collect();
    (!entries.is_empty()).then_some(Value::Object(entries))
}

fn value(value: &PropertyValue) -> Value {
    match value {
        PropertyValue::Number(number) => json!(number),
        PropertyValue::Flag(flag) => json!(flag),
        PropertyValue::Text(text) => json!(text),
    }
}

pub(crate) fn visibility_pointer(node: NodeId) -> String {
    format!("/nodes/{}/extensions/{VISIBILITY}/visible", node.0)
}

pub(crate) fn light_pointer(light: u32, property: &str) -> String {
    format!("/extensions/KHR_lights_punctual/lights/{light}/{property}")
}

pub(crate) fn animated_number(node: NodeId, name: &str, curve: &Curve<f32>) -> Value {
    json!({
        "node": node.0,
        "name": name,
        "interpolation": interpolation(curve.interpolation),
        "times": curve.times,
        "values": curve.values,
    })
}

pub(crate) fn animated_flag(node: NodeId, name: &str, switches: &Switches) -> Value {
    json!({
        "node": node.0,
        "name": name,
        "interpolation": interpolation(Interpolation::Step),
        "times": switches.times,
        "values": switches.values,
    })
}

fn interpolation(interpolation: Interpolation) -> &'static str {
    match interpolation {
        Interpolation::Step => "STEP",
        Interpolation::Linear => "LINEAR",
        Interpolation::CubicSpline => "CUBICSPLINE",
    }
}
