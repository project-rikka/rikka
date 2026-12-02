use crate::support::fixture::{EMAIL, PASSWORD, Server, address, new_key, ok, user_key};
use rikka_proton_account::{Error, Unprivatization};
use rikka_proton_pgp::{LockedKey, Pgp, PrivateKey, SignatureContext, VerificationContext};
use rikka_test_proton::{Request, ResponseFuture, response};
use serde_json::{Value, json};

const ADMIN: &str = "admin@proton.test";
struct Invited {
    organization: PrivateKey,
    unprivatization: Value,
}

fn invited(pgp: &Pgp, fingerprint_signer: &PrivateKey) -> Invited {
    let organization = new_key(pgp, "not_for_email_use@domain.tld");
    let fingerprint = organization.public_key().sha256_fingerprints()[0].clone();
    let fingerprint_signature = pgp
        .sign()
        .with_key(fingerprint_signer.clone())
        .with_context(SignatureContext::new("account.organization-fingerprint").critical(true))
        .as_utf8()
        .armored_detached(fingerprint.as_str())
        .unwrap();
    let invitation = json!({"Address": EMAIL, "Revision": 1}).to_string();
    let invitation_signature = pgp
        .sign()
        .with_key(organization.clone())
        .with_context(
            SignatureContext::new("account.unprivatization-invitation-data").critical(true),
        )
        .as_utf8()
        .armored_detached(&invitation)
        .unwrap();

    Invited {
        unprivatization: json!({
            "Code": 1000,
            "State": 1,
            "InvitationData": invitation,
            "InvitationSignature": invitation_signature,
            "InvitationEmail": EMAIL,
            "AdminEmail": ADMIN,
            "OrgKeyFingerprintSignature": fingerprint_signature,
            "OrgPublicKey": organization.public_key().export_armored().unwrap(),
            "PrivateIntent": false
        }),
        organization,
    }
}

fn admin_keys(admin: &PrivateKey) -> ResponseFuture {
    response(
        200,
        json!({
            "Code": 1000,
            "Address": {"Keys": [{
                "Flags": 3,
                "PublicKey": admin.public_key().export_armored().unwrap()
            }]}
        })
        .to_string(),
    )
}

fn routed(
    invited: Value,
    admin: PrivateKey,
) -> impl Fn(&Server, &Request) -> Option<ResponseFuture> + Send + Sync + 'static {
    move |server, request| match request.route() {
        ("GET", "/core/v4/members/me/unprivatize") => Some(response(200, invited.to_string())),
        ("GET", "/core/v4/keys/all") => Some(admin_keys(&admin)),
        ("POST", "/core/v4/keys/setup") => {
            let sent = request.json();
            let key = &sent["AddressKeys"][0];
            server.with(|state| {
                state.user_keys = vec![user_key(
                    "user-key",
                    sent["PrimaryKey"].as_str().unwrap_or_default(),
                    true,
                )];
                state.salts = vec![json!({"ID": "user-key", "KeySalt": sent["KeySalt"]})];
                state.addresses[0]["Keys"] = json!([{
                    "ID": "address-key",
                    "Flags": 3,
                    "PrivateKey": key["PrivateKey"],
                    "Token": key["Token"],
                    "Signature": key["Signature"],
                    "Primary": 1,
                    "Active": 1
                }]);
            });
            Some(ok())
        }
        ("POST", "/core/v4/members/me/unprivatize") => Some(ok()),
        _ => None,
    }
}

fn decrypt_token(
    pgp: &Pgp,
    organization: &PrivateKey,
    sealed: &Value,
    signer: &PrivateKey,
) -> String {
    let decrypted = pgp
        .decrypt()
        .with_key(organization.clone())
        .verified_by(signer.public_key())
        .with_context(VerificationContext::new(
            "account.key-token.user-unprivatization",
        ))
        .message(sealed.as_str().unwrap_or_default())
        .unwrap();
    assert!(
        decrypted.signature().is_valid(),
        "{}",
        decrypted.signature()
    );

    String::from_utf8(decrypted.into_data()).unwrap()
}

#[tokio::test(flavor = "multi_thread")]
async fn new_member_keys_open_for_organization() {
    let pgp = Pgp::new();
    let admin = new_key(&pgp, ADMIN);
    let invited = invited(&pgp, &admin);
    let server = Server::new(
        Vec::new(),
        vec![address("address-value", EMAIL, Vec::new())],
    );
    let account = server
        .account(routed(invited.unprivatization.clone(), admin.clone()))
        .await;

    let unprivatization: Unprivatization = account.unprivatization().await.unwrap();
    let verified = account
        .verify_unprivatization(&unprivatization)
        .await
        .unwrap()
        .unwrap();
    assert_eq!(verified.invitation_address(), Some(EMAIL));

    let keys = account
        .setup_keys()
        .password(PASSWORD)
        .unprivatization(&verified)
        .execute()
        .await
        .unwrap();

    let sent = server.last_body("POST", "/core/v4/keys/setup").unwrap();
    let address_key = keys
        .address_keys(&"address-value".into())
        .and_then(|ring| ring.private_keys().first().cloned())
        .unwrap();
    let token = decrypt_token(
        &pgp,
        &invited.organization,
        &sent["OrgActivationToken"],
        &address_key,
    );
    LockedKey::import(sent["OrgPrimaryUserKey"].as_str().unwrap_or_default())
        .unwrap()
        .unlock(token.as_bytes())
        .unwrap();
}

#[tokio::test(flavor = "multi_thread")]
async fn rejects_unsigned_organization_key_invitation() {
    let pgp = Pgp::new();
    let admin = new_key(&pgp, ADMIN);
    let stranger = new_key(&pgp, "stranger@proton.test");
    let invited = invited(&pgp, &stranger);
    let server = Server::new(
        Vec::new(),
        vec![address("address-value", EMAIL, Vec::new())],
    );
    let account = server
        .account(routed(invited.unprivatization.clone(), admin.clone()))
        .await;

    let unprivatization = account.unprivatization().await.unwrap();
    let error = account
        .verify_unprivatization(&unprivatization)
        .await
        .unwrap_err();

    assert!(matches!(error, Error::UntrustedOrganization(_)));
}
