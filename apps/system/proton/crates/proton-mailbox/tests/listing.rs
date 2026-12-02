use proton_mailbox::{Ask, Kind, Listing, Mailbox, Row};
use rikka_proton_mail::{Event, MessageMetadata, SystemLabel};

fn message(id: &str, unread: bool) -> MessageMetadata {
    serde_json::from_str(&format!(
        r#"{{"ID":"{id}","ConversationID":"thread-1","Subject":"Lunch","Unread":{},
            "Sender":{{"Address":"ana@proton.me","Name":"Ana"}},
            "ToList":[{{"Address":"me@proton.me","Name":"Me"}}],
            "Time":1700000000,"NumAttachments":1,"LabelIDs":["0","5"],"Size":2048}}"#,
        i32::from(unread)
    ))
    .expect("a message decodes")
}

fn event(body: &str) -> Event {
    serde_json::from_str(body).expect("an event decodes")
}

#[test]
fn next_page_appends_rows() {
    let mut mailbox = Mailbox::new();
    let ask = Ask::new(SystemLabel::Inbox.id(), Kind::Inbox, false);
    mailbox.apply_listing(
        Listing {
            rows: vec![Row::of_message(&message("message-1", true), false)],
            more: true,
        },
        &ask,
    );

    mailbox.apply_listing(
        Listing {
            rows: vec![
                Row::of_message(&message("message-1", true), false),
                Row::of_message(&message("message-2", true), false),
            ],
            more: false,
        },
        &ask.clone().at_page(1),
    );

    assert_eq!(mailbox.rows().len(), 2);
    assert_eq!(mailbox.page(), 1);
    assert!(!mailbox.has_more());
}

#[test]
fn message_event_reloads_listing() {
    let mut mailbox = Mailbox::new();

    let invalidation = mailbox.apply_event(
        &event(r#"{"EventID":"event-2","Messages":[{"ID":"message-1","Action":2}]}"#),
        false,
    );

    assert!(invalidation.listing);
    assert!(invalidation.folders);
}
