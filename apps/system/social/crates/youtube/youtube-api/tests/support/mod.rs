use serde_json::Value;

const DATA: &str = "apps/system/social/crates/youtube/youtube-api/tests/data";

pub(crate) fn answer(name: &str) -> Value {
    let path = format!("{DATA}/{name}.json");
    let bytes = std::fs::read(&path).unwrap_or_else(|error| panic!("{path}: {error}"));
    serde_json::from_slice(&bytes).expect("the recorded answer is JSON")
}
