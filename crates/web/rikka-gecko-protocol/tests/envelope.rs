use rikka_gecko_protocol::message::{Hello, Release, TargetError};
use rikka_gecko_protocol::{
    CallbackId, EmbedderMessage, EventMessage, GeckoMessage, Reply, Target, WindowId,
};
use serde_json::json;

fn window(id: &str) -> WindowId {
    WindowId::new(id).unwrap()
}

#[test]
fn parses_what_the_bridge_sends() {
    let cases: [(&str, GeckoMessage); 7] = [
        (
            r#"{"type":"hello","protocol":1,"version":"158.0.1"}"#,
            GeckoMessage::Hello(Hello {
                protocol: 1,
                version: "158.0.1".to_owned(),
            }),
        ),
        (
            r#"{"type":"event","target":"window:a1","event":"GeckoView:PageStop","data":{"success":true}}"#,
            GeckoMessage::Event(EventMessage {
                target: Target::Window(window("a1")),
                event: "GeckoView:PageStop".to_owned(),
                data: Some(json!({"success": true})),
                callback: None,
            }),
        ),
        (
            r#"{"type":"event","target":"runtime","event":"GeckoView:WebExtension:OnDisabledProcessSpawning","callback":9007199254740991}"#,
            GeckoMessage::Event(EventMessage {
                target: Target::Runtime,
                event: "GeckoView:WebExtension:OnDisabledProcessSpawning".to_owned(),
                data: None,
                callback: CallbackId::new(9007199254740991),
            }),
        ),
        (
            r#"{"type":"reply","callback":12,"success":false,"data":"No listener for GeckoView:Stop"}"#,
            GeckoMessage::Reply(Reply {
                callback: CallbackId::new(12).unwrap(),
                success: false,
                data: Some(json!("No listener for GeckoView:Stop")),
            }),
        ),
        (
            r#"{"type":"release","callback":3}"#,
            GeckoMessage::Release(Release {
                callback: CallbackId::new(3).unwrap(),
            }),
        ),
        (
            r#"{"type":"ready","window":"a1"}"#,
            GeckoMessage::Ready(rikka_gecko_protocol::message::Ready {
                window: window("a1"),
            }),
        ),
        (
            r#"{"type":"closed","window":"a1"}"#,
            GeckoMessage::Closed(rikka_gecko_protocol::message::Closed {
                window: window("a1"),
            }),
        ),
    ];
    for (frame, expected) in cases {
        let parsed: GeckoMessage =
            serde_json::from_str(frame).unwrap_or_else(|error| panic!("{frame}: {error}"));
        assert_eq!(parsed, expected, "{frame}");
    }
}

#[test]
fn targets_parse_and_format() {
    let cases: [(&str, Result<Target, TargetError>); 6] = [
        ("runtime", Ok(Target::Runtime)),
        ("named:port:17", Ok(Target::port(17))),
        ("window:3f2a", Ok(Target::Window(window("3f2a")))),
        ("window:", Err(TargetError::EmptyWindow)),
        ("named:", Err(TargetError::EmptyName)),
        ("tab:1", Err(TargetError::Unknown("tab:1".to_owned()))),
    ];
    for (text, expected) in cases {
        let parsed = text.parse::<Target>();
        assert_eq!(parsed, expected, "{text}");
        if let Ok(target) = parsed {
            assert_eq!(target.to_string(), text);
        }
    }
}

#[test]
fn callback_ids_stay_within_javascript_safe_integers() {
    for (id, valid) in [
        (0, false),
        (1, true),
        ((1 << 53) - 1, true),
        (1 << 53, false),
    ] {
        assert_eq!(CallbackId::new(id).is_some(), valid, "{id}");
        let parsed = serde_json::from_value::<CallbackId>(json!(id));
        assert_eq!(parsed.is_ok(), valid, "{id}");
    }
    assert_eq!(CallbackId::new(CallbackId::MAX).unwrap().next(), None);
}

#[test]
fn rejects_malformed_frames() {
    let frames = [
        r#"{"type":"event","target":"window:","event":"GeckoView:PageStop"}"#,
        r#"{"type":"reply","callback":0,"success":true}"#,
        r#"{"type":"open","window":"a1"}"#,
        r#"{"type":"teleport"}"#,
        r#"{"target":"runtime","event":"x"}"#,
    ];
    for frame in frames {
        assert!(
            serde_json::from_str::<GeckoMessage>(frame).is_err(),
            "{frame}"
        );
    }
    assert!(
        serde_json::from_str::<EmbedderMessage>(r#"{"type":"open","window":"","init":{}}"#)
            .is_err()
    );
}
