use std::sync::{Arc, Mutex};

use base64::prelude::{BASE64_STANDARD, Engine as _};
use rikka_proton_mail::{MessageId, MimeMessage, MimeType};
use rikka_proton_pgp::{Pgp, PrivateKey, PublicKey, SessionKey};
use serde_json::{Value, json};

use crate::support::signed_in_with;
use rikka_test_proton::{
    ADDRESS_ID, EMAIL, Request, ResponseFuture, binary_response, json_response, new_key, not_found,
};

const INTERNAL: &str = "friend@proton.test";
const PLAIN: &str = "plain@elsewhere.test";
const WKD: &str = "wkd@elsewhere.test";
const BODY: &str = "<p>quarterly <b>numbers</b></p>";

struct Keys {
    friend: PrivateKey,
    wkd: PrivateKey,
}

impl Keys {
    fn new(pgp: &Pgp) -> Keys {
        Keys {
            friend: new_key(pgp, INTERNAL),
            wkd: new_key(pgp, WKD),
        }
    }
}

fn armored(key: &PrivateKey) -> String {
    key.public_key().export_armored().unwrap()
}

fn published(request: &Request, keys: &Keys) -> Option<ResponseFuture> {
    let routed = match request.route() {
        ("GET", "/core/v4/keys/all") if request.query.contains("friend") => json!({
            "Code": 1000, "ProtonMX": true, "IsProton": 1,
            "Address": {"Keys": [{"Flags": 3, "PublicKey": armored(&keys.friend)}]}
        }),
        ("GET", "/core/v4/keys/all") if request.query.contains("wkd") => json!({
            "Code": 1000, "ProtonMX": false, "IsProton": 0,
            "Address": {"Keys": []},
            "Unverified": {"Keys": [{"Flags": 3, "Source": 1, "PublicKey": armored(&keys.wkd)}]}
        }),
        ("GET", "/core/v4/keys/all") => json!({
            "Code": 1000, "ProtonMX": false, "IsProton": 0, "Address": {"Keys": []}
        }),
        ("GET", "/contacts/v4/contacts/emails") => {
            json!({"Code": 1000, "ContactEmails": [], "Total": 0})
        }
        _ => return None,
    };
    Some(json_response(200, &routed))
}

#[tokio::test(flavor = "multi_thread")]
async fn draft_send_builds_signed_mime() {
    let pgp = Pgp::new();
    let keys = Arc::new(Keys::new(&pgp));
    let known = Arc::clone(&keys);
    let reader: Arc<std::sync::OnceLock<PublicKey>> = Arc::default();
    let sealing = Arc::clone(&reader);
    let posted: Arc<Mutex<Vec<Request>>> = Arc::default();
    let log = Arc::clone(&posted);
    let file: Arc<std::sync::OnceLock<(Vec<u8>, Vec<u8>)>> = Arc::default();

    let signed = signed_in_with(
        json!({"Sign": 1, "PGPScheme": 16, "AttachPublicKey": 1}),
        move |request: Request| {
            if let Some(found) = published(&request, &known) {
                return found;
            }
            let reader = sealing.get().unwrap().clone();
            let (packets, data) = file.get_or_init(|| {
                let (packets, data, _) = Pgp::new()
                    .encrypt()
                    .to(reader)
                    .split(b"draft file")
                    .unwrap()
                    .into_parts();
                (packets, data)
            });
            match request.route() {
                ("GET", "/mail/v4/messages/msg-1") => json_response(
                    200,
                    &json!({"Code": 1000, "Message": {
                        "ID": "msg-1", "AddressID": ADDRESS_ID, "Flags": 0,
                        "Attachments": [{
                            "ID": "att-1", "Name": "draft.txt", "MIMEType": "text/plain",
                            "KeyPackets": BASE64_STANDARD.encode(packets)
                        }]
                    }}),
                ),
                ("GET", "/mail/v4/attachments/att-1") => binary_response(200, data.clone()),
                ("POST", "/mail/v4/attachments") => {
                    let packets = request
                        .form()
                        .into_iter()
                        .find(|(name, _)| name == "KeyPackets")
                        .map(|(_, value)| BASE64_STANDARD.encode(value))
                        .unwrap();
                    log.lock().unwrap().push(request);
                    json_response(
                        200,
                        &json!({"Code": 1000, "Attachment": {
                            "ID": "att-key", "Name": "key", "MIMEType": "application/pgp-keys",
                            "KeyPackets": packets
                        }}),
                    )
                }
                ("POST", "/mail/v4/messages/msg-1") => {
                    log.lock().unwrap().push(request);
                    json_response(
                        200,
                        &json!({"Code": 1000, "Sent": {"ID": "msg-1", "Flags": 2}}),
                    )
                }
                _ => not_found(),
            }
        },
    )
    .await;
    reader.set(signed.address_key.public_key()).unwrap();

    signed
        .client
        .send(&MessageId::from("msg-1"))
        .sender(&ADDRESS_ID.into())
        .body(BODY)
        .mime_type(MimeType::Html)
        .to(PLAIN)
        .send()
        .await
        .unwrap();

    let posted = posted.lock().unwrap();
    let upload = posted
        .iter()
        .find(|request| request.path == "/mail/v4/attachments")
        .unwrap()
        .form();
    let filename = upload
        .iter()
        .find(|(name, _)| name == "Filename")
        .map(|(_, value)| String::from_utf8_lossy(value).into_owned())
        .unwrap();
    assert!(filename.starts_with(&format!("publickey - {EMAIL} - 0x")));

    let sent = posted
        .iter()
        .find(|request| request.path == "/mail/v4/messages/msg-1")
        .unwrap()
        .json();
    let package = &sent["Packages"][0];
    assert_eq!(package["MIMEType"], "multipart/mixed");
    assert_eq!(package["Addresses"][PLAIN]["Type"], 32);

    let decrypted = decrypt_with_body_key(package, &signed.address_key.public_key());
    assert!(decrypted.1);
    let content = MimeMessage::parse(&decrypted.0).content();
    let names: Vec<&str> = content
        .attachments()
        .iter()
        .map(|file| file.name())
        .collect();
    assert_eq!(names, vec!["draft.txt", filename.as_str()]);
    assert_eq!(content.attachments()[0].bytes(), b"draft file");
}

fn decrypt_with_body_key(package: &Value, signer: &PublicKey) -> (Vec<u8>, bool) {
    let key = BASE64_STANDARD
        .decode(package["BodyKey"]["Key"].as_str().unwrap())
        .unwrap();
    let data = BASE64_STANDARD
        .decode(package["Body"].as_str().unwrap())
        .unwrap();
    let decrypted = Pgp::new()
        .decrypt()
        .with_session_key(SessionKey::from_bytes(key).unwrap())
        .verified_by(signer.clone())
        .message(data)
        .unwrap();
    let signed = decrypted.signature().is_valid();
    (decrypted.into_data(), signed)
}
