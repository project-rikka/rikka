use rikka_proton_account::{
    AddressKeyFlags, KeyDifference, KeyList, PublishedKeys, SignedKeyListItem,
};
use rikka_proton_key_transparency::{Failure, Verdict};
use serde_json::{Value, json};

use crate::fixtures::EPOCH_1509;
use crate::support::{absent, api, new_key, transparency};
use rikka_test_proton::response;

fn published(email: &str, signed_key_list: Value) -> (PublishedKeys, String) {
    let key = new_key(email).public_key();
    let data = KeyList::new([SignedKeyListItem::new(
        &key,
        true,
        AddressKeyFlags::from_bits(3),
    )])
    .to_data();
    let mut list = signed_key_list;
    if list.is_object() && list.get("Data").is_none() {
        list["Data"] = Value::from(data.clone());
    }
    let keys = serde_json::from_value(json!({
        "Keys": [{"PublicKey": key.export_armored().unwrap(), "Flags": 3, "Primary": 1}],
        "SignedKeyList": list
    }))
    .unwrap();
    (keys, data)
}

#[tokio::test]
async fn inconsistent_key_lists_fail_early() {
    let api = api(|_| absent()).await;
    let transparency = transparency(api);

    let (keys, _) = published(
        "bob@proton.test",
        json!({"Signature": "signature", "Revision": 0, "MinEpochID": 3}),
    );
    let verdict = transparency
        .verify_keys(
            "bob@proton.test",
            &keys.signed_key_list_items(),
            keys.signed_key_list.as_ref(),
        )
        .await
        .unwrap();
    assert_eq!(verdict, Verdict::Failed(Failure::RevisionZero));

    let (keys, _) = published(
        "bob@proton.test",
        json!({"Signature": "signature", "Revision": 4, "MinEpochID": 3}),
    );
    let other = new_key("mallory@proton.test").public_key();
    let verdict = transparency
        .verify_keys(
            "bob@proton.test",
            &[SignedKeyListItem::new(
                &other,
                true,
                AddressKeyFlags::from_bits(3),
            )],
            keys.signed_key_list.as_ref(),
        )
        .await
        .unwrap();
    assert!(matches!(
        verdict,
        Verdict::Failed(Failure::KeyMismatch {
            difference: KeyDifference::Fingerprint,
            ..
        })
    ));
}

#[tokio::test]
async fn invalid_epoch_fails_keys() {
    let epoch: Value = serde_json::from_str(EPOCH_1509).unwrap();
    let api = api(move |request| match request.route() {
        ("GET", "/kt/v1/epochs") => response(
            200,
            json!({"Code": 1000, "Total": 1, "Epochs": [epoch.clone()]}).to_string(),
        ),
        _ => absent(),
    })
    .await;

    let (keys, _) = published(
        "carol@proton.test",
        json!({"Signature": "signature", "Revision": 4, "MinEpochID": 1500}),
    );
    let verdict = transparency(api)
        .verify_keys(
            "carol@proton.test",
            &keys.signed_key_list_items(),
            keys.signed_key_list.as_ref(),
        )
        .await
        .unwrap();
    assert!(matches!(
        verdict,
        Verdict::Failed(Failure::CertificateChain(_))
    ));
}
