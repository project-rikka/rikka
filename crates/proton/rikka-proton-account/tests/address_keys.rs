use crate::support::fixture::{
    EMAIL, PASSWORD, SALT, Server, address, address_key, new_key, ok, passphrase, token, user_key,
};
use rikka_proton_account::{Error, KeyId, SignedKeyList, SignedKeyListCheck};
use rikka_proton_pgp::{LockedKey, Pgp, PrivateKey};
use rikka_test_proton::lock_key;
use serde_json::json;

const OLD_PASSWORD: &str = "the password from before";
const OLD_SALT: &str = "AAECAwQFBgcICQoLDA0ODw==";

struct Inactive {
    server: Server,
    active_address: PrivateKey,
    revived_address: PrivateKey,
}

fn with_inactive_user_key(pgp: &Pgp) -> Inactive {
    let user = new_key(pgp, "not_for_email_use@domain.tld");
    let old_user = new_key(pgp, "not_for_email_use@domain.tld");
    let active_address = new_key(pgp, EMAIL);
    let revived_address = new_key(pgp, EMAIL);
    let active_token = token(pgp, &user);
    let old_token = token(pgp, &old_user);

    let mut old_key = user_key(
        "old-key",
        &lock_key(&old_user, passphrase(OLD_PASSWORD, OLD_SALT)),
        false,
    );
    old_key["Primary"] = json!(0);
    let mut old_address_key = address_key(
        "old-address-key",
        &lock_key(&revived_address, &old_token.secret),
        Some(&old_token),
        false,
    );
    old_address_key["Primary"] = json!(0);

    let server = Server::new(
        vec![
            user_key(
                "user-key",
                &lock_key(&user, passphrase(PASSWORD, SALT)),
                true,
            ),
            old_key,
        ],
        vec![address(
            "address-value",
            EMAIL,
            vec![
                address_key(
                    "address-key",
                    &lock_key(&active_address, &active_token.secret),
                    Some(&active_token),
                    true,
                ),
                old_address_key,
            ],
        )],
    );
    server.with(|state| {
        state
            .salts
            .push(json!({"ID": "old-key", "KeySalt": OLD_SALT}));
    });

    Inactive {
        server,
        active_address,
        revived_address,
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn reactivated_user_key_restores_address_keys() {
    let pgp = Pgp::new();
    let inactive = with_inactive_user_key(&pgp);
    let account = inactive
        .server
        .account(|server, request| match request.route() {
            ("PUT", "/core/v4/keys/user/old-key") => {
                let sent = request.json();
                server.with(|state| {
                    state.user_keys[1]["PrivateKey"] = sent["PrivateKey"].clone();
                    state.user_keys[1]["Active"] = json!(1);
                    state.addresses[0]["Keys"][1]["Active"] = json!(1);
                });
                Some(ok())
            }
            _ => None,
        })
        .await;
    let keys = account.unlock(PASSWORD).await.unwrap();
    assert_eq!(keys.unlocked_key_count(), 2);

    let reactivated = account
        .reactivate_key(&keys, &KeyId::from("old-key"))
        .old_password(OLD_PASSWORD)
        .execute()
        .await
        .unwrap();

    assert_eq!(reactivated.unlocked_key_count(), 4);

    let sent = inactive
        .server
        .last_body("PUT", "/core/v4/keys/user/old-key")
        .unwrap();
    LockedKey::import(sent["PrivateKey"].as_str().unwrap_or_default())
        .unwrap()
        .unlock(passphrase(PASSWORD, SALT))
        .unwrap();
    assert_eq!(
        sent["AddressKeyFingerprints"],
        json!([inactive.revived_address.fingerprint().as_str()])
    );

    let list: SignedKeyList =
        serde_json::from_value(sent["SignedKeyLists"]["address-value"].clone()).unwrap();
    assert_eq!(
        list.check(
            &pgp,
            &[
                inactive.active_address.public_key(),
                inactive.revived_address.public_key()
            ]
        ),
        SignedKeyListCheck::Verified
    );
    let reactivated = list
        .item_for(&inactive.revived_address.public_key())
        .unwrap();
    assert!(!reactivated.is_primary());
    assert!(!reactivated.flags().can_encrypt());
    assert!(reactivated.flags().can_verify());
}

#[tokio::test(flavor = "multi_thread")]
async fn wrong_old_password_reactivates_nothing() {
    let pgp = Pgp::new();
    let inactive = with_inactive_user_key(&pgp);
    let account = inactive.server.account(|_, _| None).await;
    let keys = account.unlock(PASSWORD).await.unwrap();

    let error = account
        .reactivate_key(&keys, &KeyId::from("old-key"))
        .old_password("not the old password")
        .execute()
        .await
        .unwrap_err();

    assert!(matches!(error, Error::KeyNotReactivated(ref key) if key.as_str() == "old-key"));
    assert!(
        inactive
            .server
            .last_body("PUT", "/core/v4/keys/user/old-key")
            .is_none()
    );
}
