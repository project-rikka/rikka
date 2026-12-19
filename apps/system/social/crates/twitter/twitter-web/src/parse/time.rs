use jiff::Timestamp;
use jiff::fmt::strtime;
use serde_json::Value;

pub(crate) fn legacy_time(text: &str) -> Option<Timestamp> {
    strtime::parse("%a %b %d %H:%M:%S %z %Y", text)
        .ok()?
        .to_timestamp()
        .ok()
}

pub(crate) fn stamp(value: &Value) -> Option<Timestamp> {
    let millis = value
        .as_i64()
        .or_else(|| value.as_str().and_then(|text| text.parse().ok()));
    match millis {
        Some(millis) => Timestamp::from_millisecond(millis).ok(),
        None => value.as_str()?.parse().ok(),
    }
}
