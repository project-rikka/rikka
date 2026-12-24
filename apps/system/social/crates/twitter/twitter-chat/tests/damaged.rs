use rikka_test_property::Property;
use twitter_chat::{decode_base64, decode_event};

use crate::support::{fixture_keys, vectors};

#[test]
fn damaged_events_never_panic() {
    let vectors = vectors();
    let keys = fixture_keys(&vectors);
    let events: Vec<Vec<u8>> = vectors
        .as_object()
        .expect("the vectors are named")
        .values()
        .filter_map(|value| decode_base64(value.as_str()?).ok())
        .filter(|bytes| decode_event(bytes).is_ok())
        .collect();
    assert!(!events.is_empty());
    Property::new().cases(2048).check(
        |source| {
            let event = source.below(events.len());
            source.damage(&events[event])
        },
        |bytes| {
            if let Ok(event) = decode_event(&bytes.0) {
                let _ = keys.open(&event, None);
            }
        },
    );
}
