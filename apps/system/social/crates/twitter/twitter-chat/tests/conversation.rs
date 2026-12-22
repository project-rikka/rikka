use twitter_chat::{
    Body, Detail, Event, KeyChangeEvent, Keys, ParticipantKey, Recipient, ReplyPreview, Thread,
    decode_base64, decode_event_base64,
};

use crate::support::fresh_identity;

const CONVERSATION: &str = "200:100";

fn pair() -> (Keys, Keys, Vec<u8>, Vec<u8>) {
    let alice = fresh_identity("100", 7);
    let bob = fresh_identity("200", 11);
    let alice_signer = alice.signing_public_key();
    let bob_signer = bob.signing_public_key();
    let bob_recipient = Recipient {
        user: "200".to_owned(),
        key_version: "1".to_owned(),
        identity_key: bob.identity_public_key(),
    };
    let alice_recipient = Recipient {
        user: "100".to_owned(),
        key_version: "1".to_owned(),
        identity_key: alice.identity_public_key(),
    };
    let mut alice = Keys::new(alice);
    let mut bob = Keys::new(bob);
    let change = alice
        .start(
            CONVERSATION,
            &[alice_recipient, bob_recipient],
            "1700000000000",
        )
        .expect("a key change");
    assert_eq!(change.conversation, "100:200");
    assert_eq!(change.signature.signature_version, "7");
    let delivered = Event {
        sequence: "1".to_owned(),
        message_id: change.signature.message_id.clone(),
        sender: "100".to_owned(),
        conversation: change.conversation.clone(),
        created_at_ms: None,
        detail: Detail::KeyChange(KeyChangeEvent {
            version: change.version.clone(),
            participants: change
                .participants
                .iter()
                .map(|participant| ParticipantKey {
                    user: participant.user.clone(),
                    wrapped_key: decode_base64(&participant.wrapped_key).expect("base64"),
                    public_key_version: Some(participant.public_key_version.clone()),
                })
                .collect(),
        }),
        signature: None,
    };
    assert!(bob.absorb(&delivered));
    (alice, bob, alice_signer, bob_signer)
}

fn delivered(outgoing: &twitter_chat::Outgoing, sequence: &str) -> Event {
    Event {
        sequence: sequence.to_owned(),
        ..outgoing.event.clone()
    }
}

#[test]
fn a_started_conversation_carries_signed_messages_both_ways() {
    let (alice, bob, alice_signer, bob_signer) = pair();
    let hello = alice
        .compose_text(CONVERSATION, "hello, bob", None)
        .expect("a message");
    let mut seen_by_bob = Thread::new();
    assert!(seen_by_bob.absorb(&bob, &delivered(&hello, "10"), Some(&alice_signer)));
    let message = &seen_by_bob.messages()[0];
    assert_eq!(message.verified, Some(true));
    assert!(matches!(&message.body, Body::Contents(contents) if contents.text == "hello, bob"));
    assert_eq!(seen_by_bob.unread_for("200"), 1);

    let preview = ReplyPreview {
        sequence: Some("10".to_owned()),
        text: Some("hello, bob".to_owned()),
        ..ReplyPreview::default()
    };
    let reply = bob
        .compose_text(CONVERSATION, "hi alice", Some(&preview))
        .expect("a reply");
    let mut seen_by_alice = Thread::new();
    seen_by_alice.absorb(&alice, &delivered(&hello, "10"), Some(&alice_signer));
    seen_by_alice.absorb(&alice, &delivered(&reply, "11"), Some(&bob_signer));
    let answer = &seen_by_alice.messages()[1];
    assert_eq!(answer.verified, Some(true));
    match &answer.body {
        Body::Contents(contents) => {
            assert_eq!(contents.text, "hi alice");
            assert_eq!(
                contents
                    .reply
                    .as_ref()
                    .and_then(|reply| reply.sequence.as_deref()),
                Some("10")
            );
        }
        other => panic!("expected contents, got {other:?}"),
    }
    assert!(
        alice
            .open(&delivered(&reply, "11"), Some(&alice_signer))
            .expect("opens")
            .verified
            == Some(false)
    );
}

#[test]
fn reactions_deletes_and_reads_fold_into_the_thread() {
    let (alice, bob, alice_signer, bob_signer) = pair();
    let hello = alice
        .compose_text(CONVERSATION, "hello", None)
        .expect("a message");
    let heart = bob
        .compose_reaction(CONVERSATION, "10", "❤️", true)
        .expect("a reaction");
    let mut thread = Thread::new();
    thread.absorb(&alice, &delivered(&heart, "11"), Some(&bob_signer));
    thread.absorb(&alice, &delivered(&hello, "10"), Some(&alice_signer));
    assert_eq!(thread.messages().len(), 1);
    assert_eq!(thread.messages()[0].reactions[0].emoji, "❤️");
    assert_eq!(
        thread.messages()[0].reactions[0].senders,
        vec!["200".to_owned()]
    );
    let unheart = bob
        .compose_reaction(CONVERSATION, "10", "❤️", false)
        .expect("a removal");
    thread.absorb(&alice, &delivered(&unheart, "12"), Some(&bob_signer));
    assert!(thread.messages()[0].reactions.is_empty());

    let read = decode_event_base64(
        &bob.mark_read(CONVERSATION, "10", 1_700_000_000_123)
            .expect("a read"),
    )
    .expect("the read event decodes");
    assert_eq!(read.sender, "200");
    assert_eq!(read.conversation, "100:200");
    assert!(
        read.signature
            .as_ref()
            .is_some_and(|signature| signature.version.as_deref() == Some("7"))
    );
    let read = Event {
        sequence: "13".to_owned(),
        ..read
    };
    assert!(thread.absorb(&alice, &read, None));
    assert_eq!(thread.read_until("200"), Some("10"));

    let deleted = Event {
        sequence: "14".to_owned(),
        detail: Detail::Delete {
            sequences: vec!["10".to_owned()],
        },
        ..read
    };
    assert!(thread.absorb(&alice, &deleted, None));
    assert_eq!(thread.messages()[0].body, Body::Deleted);
    assert!(thread.last().is_none());
}

fn edit(target: &str, text: &str) -> Vec<u8> {
    let string = |id: u8, value: &str| {
        let length = u32::try_from(value.len()).unwrap().to_be_bytes();
        [&[11, 0, id][..], &length, value.as_bytes()].concat()
    };
    let nested = [12, 0, 1, 12, 0, 4];
    [&nested[..], &string(1, target), &string(2, text), &[0; 3]].concat()
}

#[test]
fn only_its_sender_edits_a_message_in_whatever_order_events_arrive() {
    let (alice, bob, alice_signer, bob_signer) = pair();
    let hello = alice
        .compose_text(CONVERSATION, "hello", None)
        .expect("a message");
    let forged = bob
        .compose(CONVERSATION, &edit("10", "forged"))
        .expect("an edit");
    let own = alice
        .compose(CONVERSATION, &edit("10", "hello again"))
        .expect("an edit");
    let hello = (delivered(&hello, "10"), &alice_signer);
    let forged = (delivered(&forged, "11"), &bob_signer);
    let own = (delivered(&own, "12"), &alice_signer);
    for order in [[&hello, &forged, &own], [&own, &forged, &hello]] {
        let mut thread = Thread::new();
        for (event, signer) in order {
            thread.absorb(&alice, event, Some(signer));
        }
        let message = &thread.messages()[0];
        assert!(
            matches!(&message.body, Body::Contents(contents) if contents.text == "hello again")
        );
        assert_eq!(message.verified, Some(true));
    }

    let mut thread = Thread::new();
    thread.absorb(&alice, &hello.0, Some(&alice_signer));
    thread.absorb(&alice, &own.0, Some(&bob_signer));
    assert_eq!(thread.messages()[0].verified, Some(false));
}
