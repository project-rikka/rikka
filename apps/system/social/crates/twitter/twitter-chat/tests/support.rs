use base64::Engine;
use base64::engine::general_purpose::STANDARD;
use serde_json::Value;
use twitter_chat::{Event, Identity, Keys, decode_event_base64};

pub(crate) fn vectors() -> Value {
    let text = std::fs::read_to_string(
        "apps/system/social/crates/twitter/twitter-chat/tests/data/vectors.json",
    )
    .expect("the vectors are readable");
    serde_json::from_str(&text).expect("the vectors are JSON")
}

pub(crate) fn text(vectors: &Value, name: &str) -> String {
    vectors[name].as_str().expect("a string vector").to_owned()
}

pub(crate) fn base64(vectors: &Value, name: &str) -> Vec<u8> {
    STANDARD
        .decode(text(vectors, name))
        .expect("a base64 vector")
}

pub(crate) fn hex(vectors: &Value, name: &str) -> Vec<u8> {
    let text = text(vectors, name);
    (0..text.len())
        .step_by(2)
        .map(|at| u8::from_str_radix(&text[at..at + 2], 16).expect("a hex vector"))
        .collect()
}

pub(crate) fn event(vectors: &Value, name: &str) -> Event {
    decode_event_base64(&text(vectors, name)).expect("a decodable event")
}

pub(crate) fn fixture_keys(vectors: &Value) -> Keys {
    let identity = Identity::from_blob(
        text(vectors, "event_sender_id"),
        "1",
        &base64(vectors, "private_keys_concat_b64"),
    )
    .expect("the fixture identity");
    Keys::new(identity)
}

pub(crate) fn fresh_identity(user: &str, seed: u8) -> Identity {
    let mut blob = [0u8; 64];
    blob[31] = seed;
    blob[63] = seed.wrapping_add(1);
    Identity::from_blob(user, "1", &blob).expect("a valid identity")
}
