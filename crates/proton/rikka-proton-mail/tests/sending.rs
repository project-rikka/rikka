use crate::support::signed_in;
use base64::prelude::{BASE64_STANDARD, Engine as _};
use rikka_proton_mail::{MessageId, MimeType};
use rikka_proton_pgp::Pgp;
use rikka_test_proton::{ADDRESS_ID, Record, Request, SIGNED_MODULUS, json_response, not_found};
use serde_json::json;

#[tokio::test(flavor = "multi_thread")]
async fn password_recipient_gets_srp_verifier() {
    let record = Record::default();
    let log = record.clone();
    let signed = signed_in(move |request: Request| {
        log.push(&request);

        match request.route() {
            ("GET", "/auth/v4/modulus") => json_response(
                200,
                &json!({"Code": 1000, "ModulusID": "mod-1", "Modulus": SIGNED_MODULUS}),
            ),
            ("POST", "/mail/v4/messages/msg-1") => {
                json_response(200, &json!({"Code": 1000, "Sent": {"ID": "msg-1"}}))
            }
            _ => not_found(),
        }
    })
    .await;

    signed
        .client
        .send(&MessageId::from("msg-1"))
        .sender(&ADDRESS_ID.into())
        .body("the body")
        .mime_type(MimeType::PlainText)
        .password_hint("the usual one")
        .to_password("outside@other.test", "hunter2")
        .send()
        .await
        .unwrap();

    let request = record.requests();
    let sent_body = request
        .iter()
        .find(|request| request.route() == ("POST", "/mail/v4/messages/msg-1"))
        .unwrap()
        .json();
    let package = &sent_body["Packages"][0];
    let address = &package["Addresses"]["outside@other.test"];

    assert_eq!(package["Type"], json!(2));
    assert!(package["BodyKey"].is_null(), "body is not encrypted");
    assert_eq!(address["Type"], json!(2));
    assert_eq!(address["Signature"], json!(1));
    assert_eq!(address["PasswordHint"], json!("the usual one"));
    assert_eq!(address["Auth"]["ModulusID"], json!("mod-1"));
    assert_eq!(address["Auth"]["Version"], json!(4));
    assert!(address["Auth"]["Salt"].is_string());
    assert!(address["Auth"]["Verifier"].is_string());

    let pgp = Pgp::new();
    let packet = BASE64_STANDARD
        .decode(address["BodyKeyPacket"].as_str().unwrap_or_default())
        .unwrap();
    let session_key = pgp
        .decrypt()
        .with_password("hunter2")
        .session_key(packet)
        .unwrap();
    let body = BASE64_STANDARD
        .decode(package["Body"].as_str().unwrap_or_default())
        .unwrap();
    let decrypted = pgp
        .decrypt()
        .with_session_key(session_key)
        .message(body)
        .unwrap();

    assert_eq!(decrypted.data(), b"the body");

    let token = pgp
        .decrypt()
        .with_password("hunter2")
        .message(address["EncToken"].as_str().unwrap_or_default())
        .unwrap();

    assert_eq!(
        String::from_utf8_lossy(token.data()),
        address["Token"].as_str().unwrap_or_default(),
        "sealed token does not match plaintext token"
    );
}
