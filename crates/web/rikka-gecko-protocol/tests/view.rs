use rikka_gecko_protocol::geckoview::navigation::OpenWhere;
use rikka_gecko_protocol::inbound::WindowEvent;
use rikka_gecko_protocol::rikka::capture::CaptureState;
use rikka_gecko_protocol::rikka::editing::Spelling;
use serde_json::json;

use crate::support::window_event;

#[test]
fn decodes_view_events_as_the_components_build_them() {
    let WindowEvent::OpenLink(link) = window_event(
        "Rikka:View:OpenLink",
        json!({"uri": "https://example.org/next", "referrer": "https://example.org/", "where": 5}),
    ) else {
        panic!()
    };
    assert_eq!(link.target, OpenWhere::NewTabBackground);
    assert_eq!(link.referrer.as_deref(), Some("https://example.org/"));

    let WindowEvent::CertificateError(failure) = window_event(
        "Rikka:View:CertificateError",
        json!({"uri": "https://self-signed.example:8443/", "host": "self-signed.example", "port": 8443,
               "certificate": "MIIB", "overridable": true}),
    ) else {
        panic!()
    };
    assert_eq!((failure.port, failure.overridable), (8443, true));

    let WindowEvent::RikkaContextMenu(menu) = window_event(
        "Rikka:View:ContextMenu",
        json!({
            "screenX": 40, "screenY": 60.5, "baseUri": "https://example.org/", "uri": null,
            "title": null, "alt": null, "elementType": "none", "elementSrc": null,
            "textContent": null, "linkText": null, "selection": "teh",
            "editable": true, "spelling": {"misspelling": "teh", "suggestions": ["the", "tech"]},
        }),
    ) else {
        panic!()
    };
    assert_eq!(menu.menu.element_type, "none");
    assert_eq!(
        menu.spelling,
        Some(Spelling {
            misspelling: "teh".to_owned(),
            suggestions: vec!["the".to_owned(), "tech".to_owned()],
        })
    );

    let WindowEvent::CaptureChanged(capture) = window_event(
        "Rikka:View:Capture",
        json!({"camera": "muted", "microphone": "live", "screen": "off"}),
    ) else {
        panic!()
    };
    assert_eq!(
        (capture.camera, capture.microphone, capture.screen),
        (CaptureState::Muted, CaptureState::Live, CaptureState::Off)
    );
}
