use crate::support::fixture::{PASSWORD, migrated};
use rikka_proton_account::{AddressId, SignedKeyList, SignedKeyListCheck};
use rikka_proton_pgp::{KeyKind, LockedKey, Pgp};
use rikka_test_proton::response;
use serde_json::json;

#[tokio::test(flavor = "multi_thread")]
async fn post_quantum_key_cosigns_key_list() {
    let pgp = Pgp::new();
    let original_keys = migrated(&pgp);
    let account = original_keys
        .server
        .account(|server, request| match request.route() {
            ("POST", "/core/v4/keys/address") => {
                let sent = request.json();
                let stored = json!({
                    "ID": "v6-key",
                    "Version": 3,
                    "Flags": 3,
                    "PrivateKey": sent["PrivateKey"],
                    "Token": sent["Token"],
                    "Signature": sent["Signature"],
                    "Primary": 1,
                    "Active": 1
                });
                server.with(|state| {
                    state.addresses[0]["Keys"]
                        .as_array_mut()
                        .unwrap()
                        .push(stored.clone());
                });
                Some(response(
                    200,
                    json!({"Code": 1000, "Key": stored}).to_string(),
                ))
            }
            _ => None,
        })
        .await;
    let keys = account.unlock(PASSWORD).await.unwrap();

    account
        .create_address_key(&keys, &AddressId::from("address-value"))
        .kind(KeyKind::PostQuantum)
        .execute()
        .await
        .unwrap();

    let sent = original_keys
        .server
        .last_body("POST", "/core/v4/keys/address")
        .unwrap();
    assert_eq!(sent["Primary"], 1);
    let v6 = LockedKey::import(sent["PrivateKey"].as_str().unwrap_or_default())
        .unwrap()
        .public_key();
    assert_eq!(v6.version(), 6);

    let list: SignedKeyList = serde_json::from_value(sent["SignedKeyList"].clone()).unwrap();
    let v4 = original_keys.address_key.public_key();
    assert_eq!(
        list.check(&pgp, &[v4.clone(), v6.clone()]),
        SignedKeyListCheck::Verified
    );
    let items = list.key_list().unwrap().into_items();
    assert!(items[0].matches_key(&v4) && items[0].is_primary());
    assert!(items[1].matches_key(&v6) && items[1].is_primary());
    assert!(list.verify(&pgp, std::slice::from_ref(&v6)).is_valid());
    assert!(list.verify(&pgp, std::slice::from_ref(&v4)).is_valid());

    let reopened = account.unlock(PASSWORD).await.unwrap();
    let ring = reopened
        .address_keys(&AddressId::from("address-value"))
        .unwrap();
    assert_eq!(ring.private_keys().len(), 2);
    assert!(ring.private_keys().iter().any(|key| key.version() == 6));
}
