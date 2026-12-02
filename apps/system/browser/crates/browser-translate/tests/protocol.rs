use browser_translate::{Error, Limit, Message};
use serde_json::{Value, json};

fn translate(units: Value) -> Value {
    json!({"kind": "translate", "session": 7, "units": units})
}

#[test]
fn rejects_unknown_messages() {
    assert!(matches!(
        Message::parse(&json!({"kind": "explode"})),
        Err(Error::UnknownKind(kind)) if kind == "explode"
    ));
    assert!(matches!(
        Message::parse(&json!([1, 2])),
        Err(Error::Malformed("message"))
    ));
    assert!(matches!(
        Message::parse(&json!({"session": 1})),
        Err(Error::Malformed("kind"))
    ));
    assert!(Message::parse(&json!({"kind": "translate", "session": -1, "units": []})).is_err());
    for unit in [
        json!("text"),
        json!({"pre": false}),
        json!({"pre": "yes", "nodes": []}),
        json!({"nodes": [{"i": 0}]}),
        json!({"nodes": [{"i": -1, "nodes": []}]}),
        json!({"nodes": [{"i": 0, "keep": "x", "nodes": []}]}),
        json!({"nodes": [{"i": 0, "keep": 3}]}),
        json!({"nodes": [7]}),
    ] {
        assert!(
            matches!(
                Message::parse(&translate(json!([unit]))),
                Err(Error::Malformed(_))
            ),
            "{unit}"
        );
    }
}

#[test]
fn enforces_message_limits() {
    let refused = |message: Value| match Message::parse(&message) {
        Err(Error::TooLarge(limit)) => Some(limit),
        Err(Error::DuplicateId(_)) => None,
        other => panic!("{message:.80} was accepted: {other:?}"),
    };
    let long_sample = json!({"kind": "page", "lang": "", "sample": "a".repeat(100_000)});
    assert_eq!(refused(long_sample), Some(Limit::Sample));
    let units: Vec<Value> = (0..10_000)
        .map(|_| json!({"pre": false, "nodes": []}))
        .collect();
    assert_eq!(refused(translate(json!(units))), Some(Limit::Units));
    let long_unit = json!({"nodes": ["a".repeat(1_000_000)]});
    assert_eq!(
        refused(translate(json!([long_unit]))),
        Some(Limit::UnitText)
    );
    let mut deep = json!("x");
    for id in 0..200 {
        deep = json!({"i": id, "nodes": [deep]});
    }
    assert_eq!(
        refused(translate(json!([{"nodes": [deep]}]))),
        Some(Limit::Depth)
    );
    let huge = json!({"nodes": [{"i": u64::from(u32::MAX) + 1, "keep": ""}]});
    assert_eq!(refused(translate(json!([huge]))), Some(Limit::Id));
    let duplicate = json!({"nodes": [{"i": 0, "nodes": []}, {"i": 0, "keep": ""}]});
    assert_eq!(refused(translate(json!([duplicate]))), None);
}
