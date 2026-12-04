use std::sync::{Arc, Mutex};

use rikka_proton_contacts::{ContactId, MailDefaults, MessageIntent, Property, VCard, seal_vcard};
use rikka_proton_pgp::Pgp;
use serde_json::{Value, json};

use crate::support::signed_in;
use rikka_test_proton::{Record, Request, json_response, not_found};

fn contact_json(id: &str, cards: &Value) -> Value {
    json!({
        "ID": id,
        "Name": "Ada",
        "UID": format!("uid-{id}"),
        "ContactEmails": [],
        "LabelIDs": [],
        "Cards": cards
    })
}

#[tokio::test]
async fn created_contact_cards_encrypted_and_signed() {
    let record = Record::default();
    let log = record.clone();
    let signed = signed_in(move |request: Request| {
        log.push(&request);
        match request.route() {
            ("POST", "/contacts/v4/contacts") => json_response(
                200,
                &json!({
                    "Code": 1001,
                    "Responses": [{"Index": 0, "Response": {"Code": 1000, "Contact": {"ID": "new"}}}]
                }),
            ),
            _ => not_found(),
        }
    })
    .await;

    let card = VCard::new()
        .with(Property::text("FN", "Ada"))
        .with(Property::text("EMAIL", "ada@example.com"))
        .with(Property::text("TEL", "+1"));
    let outcomes = signed
        .client
        .create([card])
        .groups_from_categories(true)
        .execute()
        .await
        .unwrap();

    assert!(outcomes[0].is_ok());
    assert_eq!(
        outcomes[0]
            .body()
            .contact
            .as_ref()
            .map(|contact| contact.id.as_str()),
        Some("new")
    );

    let body = record
        .requests()
        .iter()
        .find(|request| request.method == "POST")
        .map(Request::json)
        .unwrap();
    assert_eq!(body["Overwrite"], 0);
    assert_eq!(body["Labels"], 1);
    let kinds: Vec<i64> = body["Contacts"][0]["Cards"]
        .as_array()
        .unwrap()
        .iter()
        .filter_map(|card| card["Type"].as_i64())
        .collect();
    assert_eq!(kinds, vec![3, 2]);
}

#[tokio::test]
async fn merge_updates_first_deletes_rest() {
    let pgp = Pgp::new();
    let record = Record::default();
    let log = record.clone();
    let stored: Arc<Mutex<Vec<(String, Value)>>> = Arc::new(Mutex::new(Vec::new()));
    let served = stored.clone();
    let signed = signed_in(move |request: Request| {
        log.push(&request);
        let path = request.path.clone();
        match request.route() {
            ("GET", _) if path.starts_with("/contacts/v4/contacts/") => {
                let id = path.trim_start_matches("/contacts/v4/contacts/").to_owned();
                let cards = served
                    .lock()
                    .unwrap()
                    .iter()
                    .find(|(contact_id, _)| *contact_id == id)
                    .map(|(_, cards)| cards.clone())
                    .unwrap_or(Value::Null);
                json_response(
                    200,
                    &json!({"Code": 1000, "Contact": contact_json(&id, &cards)}),
                )
            }
            ("PUT", "/contacts/v4/contacts/first") => {
                json_response(200, &json!({"Code": 1000, "Contact": {"ID": "first"}}))
            }
            ("PUT", "/contacts/v4/contacts/delete") => json_response(
                200,
                &json!({"Code": 1001, "Responses": [{"ID": "second", "Response": {"Code": 1000}}]}),
            ),
            _ => not_found(),
        }
    })
    .await;

    for (id, phone) in [("first", "+1 111"), ("second", "+1 222")] {
        let card = VCard::new()
            .with(Property::text("FN", id))
            .with(Property::text("EMAIL", "same@example.com"))
            .with(Property::text("TEL", phone));
        let cards = seal_vcard(&pgp, &card, &signed.user_key).unwrap();
        stored
            .lock()
            .unwrap()
            .push((id.to_owned(), serde_json::to_value(&cards).unwrap()));
    }

    let merged = signed
        .client
        .merge(&[ContactId::from("first"), ContactId::from("second")])
        .await
        .unwrap();
    assert_eq!(merged.id.as_str(), "first");

    let request = record.requests();
    let deleted = request
        .iter()
        .find(|request| request.path == "/contacts/v4/contacts/delete")
        .map(Request::json)
        .unwrap();
    assert_eq!(deleted["IDs"], json!(["second"]));
    let update = request
        .iter()
        .find(|request| request.method == "PUT" && request.path == "/contacts/v4/contacts/first")
        .map(Request::json)
        .unwrap();
    let cards: Vec<rikka_proton_contacts::ContactCard> =
        serde_json::from_value(update["Cards"].clone()).unwrap();
    let decrypted = rikka_proton_contacts::decrypt_cards(
        &pgp,
        &cards,
        &rikka_proton_pgp::KeyRing::new().with_private(signed.user_key.clone()),
    );
    assert_eq!(decrypted.vcard().formatted_name().as_deref(), Some("first"));
    assert_eq!(decrypted.vcard().properties_named("TEL").count(), 2);
    assert_eq!(decrypted.vcard().emails().count(), 1);
}

#[tokio::test]
async fn missing_address_is_send_error() {
    let signed = signed_in(|request: Request| match request.route() {
        ("GET", "/core/v4/keys/all") => {
            json_response(422, &json!({"Code": 33102, "Error": "Address missing"}))
        }
        _ => not_found(),
    })
    .await;

    let send = signed
        .client
        .send_preferences(
            "ghost@proton.test",
            &MailDefaults::default(),
            &MessageIntent::default(),
        )
        .await
        .unwrap();
    assert_eq!(
        send.error,
        Some(rikka_proton_contacts::PreferenceError::EmailAddress(
            "Address missing".to_owned()
        ))
    );

    let verification = signed
        .client
        .verification_keys("ghost@proton.test")
        .await
        .unwrap();
    assert!(verification.keys.is_empty());
    assert_eq!(verification.errors, ["Address missing"]);
}
