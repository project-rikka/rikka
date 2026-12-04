use crate::support::fixture::{PASSWORD, Server};
use rikka_proton_account::Error;
use rikka_test_proton::response;
use serde_json::{Value, json};

fn settings_response(proof: Option<String>) -> rikka_test_proton::ResponseFuture {
    let mut body = json!({
        "Code": 1000,
        "UserSettings": {"Email": {"Value": "new@proton.test", "Status": 0}, "Locale": "fr_FR"}
    });
    if let Some(proof) = proof {
        body["ServerProof"] = Value::String(proof);
    }

    response(200, body.to_string())
}

#[tokio::test(flavor = "multi_thread")]
async fn scoped_change_sends_inline_proof() {
    let server = Server::new(Vec::new(), Vec::new());
    let account = server
        .account(|server, request| match request.route() {
            ("PUT", "/core/v4/settings/email") => {
                Some(settings_response(Some(server.prove(&request.json()))))
            }
            _ => None,
        })
        .await;

    let settings = account
        .set_recovery_email("new@proton.test")
        .password(PASSWORD)
        .totp("123456")
        .keep_password_scope()
        .execute()
        .await
        .unwrap();

    assert_eq!(
        settings.email().and_then(|email| email.value.as_deref()),
        Some("new@proton.test")
    );

    let sent = server.last_body("PUT", "/core/v4/settings/email").unwrap();
    assert_eq!(sent["Email"], "new@proton.test");
    assert_eq!(sent["SRPSession"], "srp-session");
    assert_eq!(sent["TwoFactorCode"], "123456");
    assert_eq!(sent["PersistPasswordScope"], true);
    assert!(sent["ClientProof"].is_string());
}

#[tokio::test(flavor = "multi_thread")]
async fn scoped_change_rejects_invalid_server_proof() {
    let server = Server::new(Vec::new(), Vec::new());
    let account = server
        .account(|_, request| match request.route() {
            ("PUT", "/core/v4/settings/2fa") => {
                Some(settings_response(Some("bm90LWEtcHJvb2Y=".to_owned())))
            }
            _ => None,
        })
        .await;

    let error = account
        .disable_second_factor()
        .password(PASSWORD)
        .execute()
        .await
        .unwrap_err();

    assert!(matches!(
        error,
        Error::Pgp(rikka_proton_pgp::Error::ServerProof)
    ));
}
