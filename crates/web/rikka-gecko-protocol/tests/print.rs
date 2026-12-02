use rikka_gecko_protocol::inbound::WindowEvent;
use serde_json::{Value, json};

use crate::support::window_event;

#[test]
fn decodes_print_and_pdf_events() {
    let cases: [(&str, Value); 2] = [
        (
            "GeckoView:DotPrintRequest",
            json!({"canonicalBrowsingContextId": 4294967309u64}),
        ),
        (
            "GeckoView:SavePdf",
            json!({
                "url": "blob:resource://pdf.js/0f2c",
                "filename": "report.pdf",
                "originalUrl": "https://example.org/report.pdf",
                "isPrivate": false,
                "skipConfirmation": true,
                "requestExternalApp": false,
            }),
        ),
    ];
    let decoded: Vec<WindowEvent> = cases
        .into_iter()
        .map(|(event, data)| window_event(event, data))
        .collect();

    let WindowEvent::DotPrintRequest(request) = &decoded[0] else {
        panic!()
    };
    assert_eq!(request.canonical_browsing_context_id, 4294967309);

    let WindowEvent::SavePdf(save) = &decoded[1] else {
        panic!()
    };
    assert_eq!(save.filename, "report.pdf");
}
