use crate::support::fixture::{PASSWORD, Server};
use rikka_test_proton::response;
use serde_json::{Value, json};

#[tokio::test(flavor = "multi_thread")]
async fn login_sends_collected_payload_by_default() {
    let server = Server::new(Vec::new(), Vec::new());
    let account = server
        .account(|server, request| match request.route() {
            ("POST", "/auth/v4") => Some(response(
                200,
                json!({
                    "Code": 1000,
                    "UID": "uid-value",
                    "UserID": "user-value",
                    "AccessToken": "access-value",
                    "RefreshToken": "refresh-value",
                    "Scopes": ["self"],
                    "ServerProof": server.prove(&request.json()),
                    "PasswordMode": 1
                })
                .to_string(),
            )),
            _ => None,
        })
        .await;

    account
        .login()
        .username("tester")
        .password(PASSWORD)
        .execute()
        .await
        .unwrap();
    let collected = server.last_body("POST", "/auth/v4").unwrap();
    assert!(collected["Payload"]["pass-linux-v4-challenge-0"]["v"].is_string());

    let session = server.last_body("POST", "/auth/v4/sessions").unwrap();
    assert!(session["Payload"]["pass-linux-v4-challenge-0"].is_object());

    account
        .login()
        .username("tester")
        .password(PASSWORD)
        .payload(json!({"custom": "frame"}))
        .execute()
        .await
        .unwrap();
    let given = server.last_body("POST", "/auth/v4").unwrap();
    assert_eq!(given["Payload"], json!({"custom": "frame"}));
    assert_ne!(given["Payload"], Value::Null);
}
