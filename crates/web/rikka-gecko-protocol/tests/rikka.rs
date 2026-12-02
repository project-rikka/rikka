use rikka_gecko_protocol::inbound::RuntimeEvent;
use rikka_gecko_protocol::rikka::notifications::{NotificationClicked, NotificationClosed};
use serde_json::{Value, json};

use crate::support::{runtime_event, sent_data};

#[test]
fn relays_notifications_both_ways() {
    let RuntimeEvent::ShowNotification(shown) = runtime_event(
        "Rikka:Notification:Show",
        json!({
            "name": "https://chat.example#4",
            "title": "New message",
            "text": "Hi",
            "imageUrl": "https://chat.example/avatar.png",
            "origin": "https://chat.example",
            "lang": null,
            "dir": "auto",
            "silent": false,
            "requireInteraction": true,
            "private": false,
            "actions": [{"action": "reply", "title": "Reply"}],
        }),
    ) else {
        panic!()
    };
    assert_eq!(shown.actions[0].action, "reply");
    assert!(shown.require_interaction);

    let RuntimeEvent::CloseNotification(closed) = runtime_event(
        "Rikka:Notification:Close",
        json!({"name": "https://chat.example#4"}),
    ) else {
        panic!()
    };
    assert_eq!(closed.name, shown.name);

    let cases: [(Value, Value); 3] = [
        (
            sent_data(&NotificationClicked {
                name: "n".to_owned(),
                action: Some("reply".to_owned()),
            }),
            json!({"name": "n", "action": "reply"}),
        ),
        (
            sent_data(&NotificationClicked {
                name: "n".to_owned(),
                action: None,
            }),
            json!({"name": "n", "action": null}),
        ),
        (
            sent_data(&NotificationClosed {
                name: "n".to_owned(),
            }),
            json!({"name": "n"}),
        ),
    ];
    for (sent, expected) in cases {
        assert_eq!(sent, expected);
    }
}
