use twitter_chat::{
    Body, Contents, Detail, Entry, Event, MessageCreate, Thread, attachment_key,
    decode_event_base64, decrypt_file, message_key, message_payload,
};

use crate::support::{base64, event, fixture_keys, hex, text, vectors};

#[test]
fn message_and_attachment_keys_follow_the_reference_derivation() {
    let vectors = vectors();
    let cases = [
        (
            "message_key_conversation_key_hex",
            "message_key_sender_id",
            "message_key_message_id",
            "message_key_hex",
        ),
        (
            "message_key_short_conversation_key_hex",
            "message_key_short_sender_id",
            "message_key_short_message_id",
            "message_key_short_hex",
        ),
    ];
    for (conversation_key, sender, message_id, expected) in cases {
        let conversation_key: [u8; 32] = hex(&vectors, conversation_key)
            .try_into()
            .expect("32 bytes");
        let derived = message_key(
            &conversation_key,
            &text(&vectors, sender),
            &text(&vectors, message_id),
        );
        assert_eq!(derived.to_vec(), hex(&vectors, expected), "{expected}");
    }
    let message: [u8; 32] = hex(&vectors, "message_key_hex")
        .try_into()
        .expect("32 bytes");
    let id = text(&vectors, "message_key_message_id");
    assert_eq!(
        attachment_key(&message, &id).to_vec(),
        hex(&vectors, "message_key_first_attachment_key_hex")
    );
    assert_eq!(
        attachment_key(&message, &format!("{id}#1")).to_vec(),
        hex(&vectors, "message_key_second_attachment_key_hex")
    );
}

#[test]
fn encrypted_files_open_under_their_attachment_keys() {
    let vectors = vectors();
    for (key, encrypted, plaintext) in [
        (
            "message_key_first_attachment_key_hex",
            "media_first_encrypted_b64",
            "media_first_plaintext_b64",
        ),
        (
            "message_key_second_attachment_key_hex",
            "media_second_encrypted_b64",
            "media_second_plaintext_b64",
        ),
    ] {
        let key: [u8; 32] = hex(&vectors, key).try_into().expect("32 bytes");
        let encrypted = base64(&vectors, encrypted);
        assert_eq!(
            decrypt_file(&key, &encrypted).expect("the file decrypts"),
            base64(&vectors, plaintext)
        );
        assert!(decrypt_file(&key, &encrypted[..encrypted.len() - 20]).is_err());
    }
}

fn opened_text(keys: &twitter_chat::Keys, event: &Event, signer: &[u8]) -> (String, Option<bool>) {
    let opened = keys.open(event, Some(signer)).expect("the message opens");
    match opened.entry {
        Entry::Message(Contents { text, .. }) => (text, opened.verified),
        other => panic!("expected a message, got {other:?}"),
    }
}

#[test]
fn reference_events_decrypt_and_verify() {
    let vectors = vectors();
    let mut keys = fixture_keys(&vectors);
    let signer = base64(&vectors, "signing_public_b64");
    assert!(keys.absorb(&event(&vectors, "event_key_change_b64")));
    assert!(keys.absorb(&event(&vectors, "event_key_change_message_key_b64")));
    assert!(keys.has_keys(&text(&vectors, "event_conversation_id")));
    for (name, expected) in [
        ("event_message_b64", "event_message_text"),
        ("event_message_key_b64", "event_message_key_text"),
        ("event_reply_valid_b64", "event_reply_text"),
    ] {
        let (opened, verified) = opened_text(&keys, &event(&vectors, name), &signer);
        assert_eq!(opened, text(&vectors, expected), "{name}");
        assert_eq!(verified, Some(true), "{name}");
    }
    let (plain, _) = opened_text(&keys, &event(&vectors, "event_unencrypted_b64"), &signer);
    assert_eq!(plain, text(&vectors, "event_unencrypted_text"));
    let read = event(&vectors, "event_unsigned_read_receipt_b64");
    assert!(matches!(read.detail, Detail::Read { ref until, .. } if until == "42"));
    assert!(decode_event_base64(&text(&vectors, "event_garbage_b64")).is_err());
}

#[test]
fn a_message_without_its_key_waits_locked_until_the_key_arrives() {
    let vectors = vectors();
    let mut keys = fixture_keys(&vectors);
    let signer = base64(&vectors, "signing_public_b64");
    let mut thread = Thread::new();
    let message = event(&vectors, "event_message_b64");
    assert!(thread.absorb(&keys, &message, Some(&signer)));
    assert_eq!(thread.messages()[0].body, Body::Locked);
    keys.absorb(&event(&vectors, "event_key_change_b64"));
    assert!(thread.reopen(&keys, |_| Some(signer.clone())));
    match &thread.messages()[0].body {
        Body::Contents(contents) => assert_eq!(contents.text, text(&vectors, "event_message_text")),
        other => panic!("expected contents, got {other:?}"),
    }
}

#[test]
fn signature_payloads_match_the_reference_layout() {
    let vectors = vectors();
    let event = Event {
        sequence: String::new(),
        message_id: "11111111-2222-3333-4444-555555555555".to_owned(),
        sender: "1491585161162473473".to_owned(),
        conversation: "1491585161162473473:2".to_owned(),
        created_at_ms: None,
        detail: Detail::Other,
        signature: None,
    };
    let mut create = MessageCreate {
        contents: b"Hello".to_vec(),
        key_version: Some("5".to_owned()),
        contents_version: 0,
        should_notify: true,
    };
    assert_eq!(
        message_payload(&event, &create, 10).as_deref(),
        Some(text(&vectors, "payload_message_v10").as_str())
    );
    create.contents_version = 1;
    assert_eq!(
        message_payload(&event, &create, 10).as_deref(),
        Some(text(&vectors, "payload_message_v10_cev1").as_str())
    );
    assert_eq!(
        message_payload(&event, &create, 7).as_deref(),
        Some(
            "MessageCreateEvent,11111111-2222-3333-4444-555555555555,1491585161162473473,2:1491585161162473473,5,SGVsbG8"
        )
    );
}
