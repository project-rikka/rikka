use serde_json::Value;

pub(crate) fn at<'a>(value: &'a Value, path: &[&str]) -> Option<&'a Value> {
    path.iter()
        .try_fold(value, |value, key| value.get(*key))
        .filter(|value| !value.is_null())
}

pub(crate) fn text<'a>(value: &'a Value, path: &[&str]) -> Option<&'a str> {
    at(value, path).and_then(Value::as_str)
}

pub(crate) fn owned(value: &Value, path: &[&str]) -> Option<String> {
    text(value, path)
        .filter(|text| !text.is_empty())
        .map(str::to_owned)
}

pub(crate) fn number(value: &Value, path: &[&str]) -> Option<u64> {
    let value = at(value, path)?;
    value
        .as_u64()
        .or_else(|| value.as_str().and_then(|text| text.parse().ok()))
        .or_else(|| {
            value
                .as_f64()
                .filter(|float| *float >= 0.0)
                .map(|float| float as u64)
        })
}

pub(crate) fn flag(value: &Value, path: &[&str]) -> bool {
    at(value, path).is_some_and(|value| {
        value
            .as_bool()
            .unwrap_or_else(|| value.as_str() == Some("true"))
    })
}

pub(crate) fn array<'a>(value: &'a Value, path: &[&str]) -> &'a [Value] {
    at(value, path)
        .and_then(Value::as_array)
        .map_or(&[], Vec::as_slice)
}

pub(crate) fn typename(value: &Value) -> &str {
    text(value, &["__typename"])
        .or_else(|| text(value, &["type"]))
        .unwrap_or_default()
}

pub(crate) fn id<T: From<u64>>(value: &Value, path: &[&str]) -> Option<T> {
    number(value, path).map(T::from)
}

pub(crate) fn find_object<'a>(value: &'a Value, key: &str) -> Option<&'a Value> {
    match value {
        Value::Object(map) => {
            if map.get(key).is_some_and(Value::is_array) {
                return Some(value);
            }
            map.values().find_map(|child| find_object(child, key))
        }
        Value::Array(items) => items.iter().find_map(|child| find_object(child, key)),
        _ => None,
    }
}
