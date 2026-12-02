use rikka_gecko_protocol::geckoview::session::SessionContextId;
use serde_json::json;

#[test]
fn derives_session_context_ids_like_java_big_integer_hex() {
    let cases = [
        ("", "gvctx0"),
        ("a", "gvctx61"),
        ("abc", "gvctx616263"),
        ("\u{1}", "gvctx1"),
        ("\0a", "gvctx61"),
        ("é", "gvctx-3c57"),
        ("éa", "gvctx-3c569f"),
    ];
    for (context, expected) in cases {
        assert_eq!(
            SessionContextId::from_unsafe(context).as_str(),
            expected,
            "{context:?}"
        );
        let parsed: SessionContextId = serde_json::from_value(json!(expected)).unwrap();
        assert_eq!(parsed.as_str(), expected);
    }
    for invalid in ["", "gvctx", "gvctxZZ", "context-1"] {
        assert!(
            serde_json::from_value::<SessionContextId>(json!(invalid)).is_err(),
            "{invalid}"
        );
    }
}
