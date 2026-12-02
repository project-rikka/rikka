use rikka_proton_calendar::{
    Attendee, CalendarEvent, CalendarId, CalendarInvitation, DateValue, Error, Event,
    EventVerification, Organizer, attendee_token,
};
use rikka_proton_pgp::{Pgp, SignatureContext};
use serde_json::{Value, json};

use crate::support::{CALENDAR_PASSPHRASE, calendar_fixture, decoded_query, signed_in};
use rikka_test_proton::{ADDRESS_ID, EMAIL, Record, Request, json_response, new_key, not_found};

const CALENDAR: &str = "/calendar/v2/calendar/bootstrap";

fn stored_from(payload: &Value, id: &str) -> Value {
    let authored = |cards: &Value| -> Value {
        Value::Array(
            cards
                .as_array()
                .cloned()
                .unwrap_or_default()
                .into_iter()
                .map(|mut card| {
                    card["Author"] = json!(EMAIL);
                    card
                })
                .collect(),
        )
    };
    json!({
        "ID": id,
        "CalendarID": "calendar",
        "Author": EMAIL,
        "SharedKeyPacket": payload["SharedKeyPacket"],
        "CalendarKeyPacket": payload["CalendarKeyPacket"],
        "SharedEvents": authored(&payload["SharedEventContent"]),
        "CalendarEvents": authored(&payload["CalendarEventContent"]),
        "AttendeesEvents": authored(&payload["AttendeesEventContent"]),
        "AttendeesInfo": {"Attendees": [], "MoreAttendees": 0},
        "Notifications": payload["Notifications"],
    })
}

#[tokio::test]
async fn unlock_opens_rotated_keys() {
    let pgp = Pgp::new();
    let address_key = new_key(&pgp, EMAIL);
    let fixture = calendar_fixture(&pgp, &address_key);
    let (bootstrap, passphrases) = (fixture.bootstrap.clone(), fixture.passphrases.clone());
    let signed = signed_in(address_key, move |request: Request| match request.route() {
        ("GET", CALENDAR) => json_response(200, &bootstrap),
        ("GET", "/calendar/v1/calendar/passphrases") => json_response(200, &passphrases),
        _ => not_found(),
    })
    .await;

    let unlocked = signed
        .client
        .unlock(&CalendarId::from("calendar"))
        .await
        .unwrap();

    assert_eq!(unlocked.keys().len(), 2);
    assert_eq!(unlocked.member().id().as_str(), "member");
    assert_eq!(unlocked.address_id().as_str(), ADDRESS_ID);
    assert_eq!(
        unlocked.primary_key().unwrap().fingerprint(),
        fixture.key.fingerprint()
    );
    assert!(
        unlocked
            .keys()
            .find_private(&fixture.old_key.fingerprint())
            .is_some()
    );
    assert_eq!(unlocked.settings().default_event_duration(), 30);
}

#[tokio::test]
async fn synced_events_round_trip() {
    let pgp = Pgp::new();
    let address_key = new_key(&pgp, EMAIL);
    let fixture = calendar_fixture(&pgp, &address_key);
    let (bootstrap, passphrases) = (fixture.bootstrap.clone(), fixture.passphrases.clone());
    let requests_record = Record::default();
    let log = requests_record.clone();
    let signed = signed_in(address_key, move |request: Request| {
        log.push(&request);
        match request.route() {
            ("GET", CALENDAR) => json_response(200, &bootstrap),
            ("GET", "/calendar/v1/calendar/passphrases") => json_response(200, &passphrases),
            ("GET", "/core/v4/addresses/canonical") => json_response(
                200,
                &json!({
                    "Code": 1001,
                    "Responses": [{"Email": "Guest@Example.com", "Response": {"Code": 1000, "CanonicalEmail": "guest@example.com"}}]
                }),
            ),
            ("PUT", "/calendar/v1/calendar/events/sync") => {
                let body = request.json();
                let count = body["Events"].as_array().map_or(0, Vec::len);
                let responses: Vec<Value> = (0..count)
                    .map(|index| json!({"Index": index, "Response": {"Code": 1000, "Event": {"ID": format!("event-{index}")}}}))
                    .collect();
                json_response(200, &json!({"Code": 1001, "Responses": responses}))
            }
            _ => not_found(),
        }
    })
    .await;
    let unlocked = signed
        .client
        .unlock(&CalendarId::from("calendar"))
        .await
        .unwrap();

    let start = DateValue::parse("20240610T090000", Some("Europe/Paris")).unwrap();
    let event = Event::new("sync@proton.me", start)
        .with_summary("Review")
        .with_organizer(Organizer::new(EMAIL))
        .with_attendee(Attendee::new("Guest@Example.com"));
    let outcomes = signed
        .client
        .sync(&unlocked)
        .create(event)
        .delete(&rikka_proton_calendar::EventId::from("old"))
        .execute()
        .await
        .unwrap();
    assert_eq!(outcomes.len(), 2);
    assert!(outcomes.iter().all(|outcome| outcome.is_ok()));
    assert_eq!(
        outcomes[0].body().event().map(|event| event.id().as_str()),
        Some("event-0")
    );

    let body = requests_record
        .requests()
        .iter()
        .find(|request| request.path == "/calendar/v1/calendar/events/sync")
        .map(Request::json)
        .unwrap();
    assert_eq!(body["MemberID"], "member");
    let created = &body["Events"][0];
    assert_eq!(created["Overwrite"], 0);
    assert_eq!(created["Event"]["Permissions"], 1);
    assert_eq!(created["Event"]["IsOrganizer"], 1);
    assert_eq!(created["Event"]["Notifications"], Value::Null);
    assert_eq!(
        created["Event"]["Attendees"][0]["Token"],
        attendee_token("guest@example.com", "sync@proton.me")
    );
    assert_eq!(body["Events"][1], json!({"ID": "old", "DeletionReason": 0}));

    let record: CalendarEvent =
        serde_json::from_value(stored_from(&created["Event"], "event-0")).unwrap();
    let decrypted = signed.client.open(&unlocked, &record).await.unwrap();
    assert_eq!(decrypted.verification(), EventVerification::Successful);
    assert_eq!(decrypted.event().summary().as_deref(), Some("Review"));
    assert!(decrypted.uses_default_notifications());
    assert_eq!(decrypted.event().alarms().unwrap().len(), 1);
}

#[tokio::test]
async fn accept_verifies_and_signs_passphrase() {
    let pgp = Pgp::new();
    let address_key = new_key(&pgp, EMAIL);
    let sender = new_key(&pgp, "sharer@proton.test");
    let session = rikka_proton_pgp::SessionKey::generate();
    let passphrase = pgp
        .encrypt()
        .to(address_key.public_key())
        .with_session_key(session.clone())
        .as_utf8()
        .armored_message(CALENDAR_PASSPHRASE)
        .unwrap();
    let signature = pgp
        .sign()
        .with_key(sender.clone())
        .with_context(SignatureContext::new("calendar.sharing.invite").critical(true))
        .armored_detached(session.as_bytes())
        .unwrap();
    let invitation: CalendarInvitation = serde_json::from_value(json!({
        "CalendarInvitationID": "invitation",
        "CalendarID": "shared",
        "Email": EMAIL,
        "Passphrase": passphrase,
        "PassphraseID": "pass",
        "Permissions": 112,
        "Status": 0,
        "Signature": signature
    }))
    .unwrap();

    let requests_record = Record::default();
    let log = requests_record.clone();
    let signed = signed_in(address_key.clone(), move |request: Request| {
        log.push(&request);
        match request.route() {
            ("PUT", "/calendar/v1/shared/invitations/address-value/accept") => {
                json_response(200, &json!({"Code": 1000}))
            }
            _ => not_found(),
        }
    })
    .await;

    let stranger = new_key(&pgp, "stranger@proton.test");
    assert!(matches!(
        signed
            .client
            .accept_invitation(&invitation, &[stranger.public_key()])
            .await,
        Err(Error::PassphraseSignature)
    ));
    signed
        .client
        .accept_invitation(&invitation, &[sender.public_key()])
        .await
        .unwrap();

    let accepted = requests_record
        .requests()
        .iter()
        .find(|request| request.method == "PUT")
        .map(Request::json)
        .unwrap();
    let status = pgp
        .verify()
        .with_key(address_key.public_key())
        .as_utf8()
        .detached(CALENDAR_PASSPHRASE, accepted["Signature"].as_str().unwrap());
    assert!(status.is_valid(), "{status}");
}

#[tokio::test]
async fn only_proton_attendees_get_session_key() {
    let pgp = Pgp::new();
    let proton = new_key(&pgp, "friend@proton.test");
    let armored = proton.public_key().export_armored().unwrap();
    let signed = signed_in(new_key(&pgp, EMAIL), move |request: Request| match request.route() {
        ("GET", "/core/v4/keys/all") if decoded_query(&request).contains("friend@proton.test") => json_response(
            200,
            &json!({"Code": 1000, "Address": {"Keys": [{"Flags": 3, "Primary": 1, "PublicKey": armored}]}, "ProtonMX": true}),
        ),
        ("GET", "/core/v4/keys/all") => json_response(200, &json!({"Code": 1000, "Address": {"Keys": []}, "ProtonMX": false})),
        _ => not_found(),
    })
    .await;

    let event = Event::new(
        "party@proton.me",
        DateValue::utc("2024-06-01T10:00:00Z".parse().unwrap()),
    )
    .with_organizer(Organizer::new(EMAIL))
    .with_attendee(Attendee::new(EMAIL))
    .with_attendee(Attendee::new("friend@proton.test"))
    .with_attendee(Attendee::new("stranger@example.com"));
    let keys = signed.client.proton_attendee_keys(&event).await.unwrap();

    assert_eq!(keys.len(), 1);
    assert_eq!(keys[0].0, "friend@proton.test");
    assert_eq!(keys[0].1.fingerprint(), proton.fingerprint());

    assert!(matches!(
        signed.client.encryption_key("stranger@example.com").await,
        Err(Error::NoInviteeKey(_))
    ));
}
