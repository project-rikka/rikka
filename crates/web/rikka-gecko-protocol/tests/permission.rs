use rikka_gecko_protocol::geckoview::permission::{
    ContentPermissionRequest, MediaPermissionRequest, PermissionKind,
};
use rikka_gecko_protocol::inbound::WindowEvent;
use serde_json::{Value, json};

use crate::support::window_event;

fn camera() -> Value {
    json!({
        "type": "videoinput",
        "id": "cam-raw",
        "rawId": "cam-raw",
        "name": "Integrated Camera",
        "mediaSource": "camera",
    })
}

#[test]
fn decodes_permission_requests_as_the_prompt_builds_them() {
    let cases: [(&str, Value); 5] = [
        (
            "GeckoView:ContentPermission",
            json!({
                "uri": "https://maps.example/",
                "thirdPartyOrigin": "https://maps.example",
                "principal": "eyJ9",
                "perm": "geolocation",
                "value": 0,
                "contextId": null,
                "privateMode": false,
                "requestId": "b3c7d1a0-1111-2222-3333-444455556666",
            }),
        ),
        (
            "GeckoView:ContentPermission",
            json!({
                "uri": "https://video.example/",
                "thirdPartyOrigin": "https://video.example",
                "principal": "eyJ9",
                "perm": "autoplay-media-audible",
                "value": 0,
                "contextId": "gvctx776f726b",
                "privateMode": true,
                "requestId": "r2",
            }),
        ),
        (
            "GeckoView:MediaPermission",
            json!({"video": [camera()], "audio": null, "uri": "https://meet.example/"}),
        ),
        (
            "GeckoView:AndroidPermission",
            json!({"perms": ["android.permission.CAMERA"]}),
        ),
        (
            "GeckoView:MediaRecordingStatusChanged",
            json!({"devices": [{"type": "camera", "status": "recording"}]}),
        ),
    ];
    let decoded: Vec<WindowEvent> = cases
        .into_iter()
        .map(|(event, data)| window_event(event, data))
        .collect();

    let WindowEvent::ContentPermissionRequest(ContentPermissionRequest(geolocation)) = &decoded[0]
    else {
        panic!()
    };
    assert_eq!(geolocation.kind(), Some(PermissionKind::Geolocation));
    assert_eq!(
        geolocation.request_id.as_deref(),
        Some("b3c7d1a0-1111-2222-3333-444455556666")
    );

    let WindowEvent::ContentPermissionRequest(ContentPermissionRequest(autoplay)) = &decoded[1]
    else {
        panic!()
    };
    assert_eq!(autoplay.kind(), Some(PermissionKind::AutoplayAudible));

    let WindowEvent::MediaPermissionRequest(MediaPermissionRequest { video, audio, .. }) =
        &decoded[2]
    else {
        panic!()
    };
    assert_eq!(video.as_ref().unwrap()[0].raw_id, "cam-raw");
    assert_eq!(audio, &None);
}
