use rikka_llm_providers::{Backend, Credential, Error, Renewal};
use serde_json::json;

fn backend(id: &str) -> Backend {
    Backend::from_id(id).expect("backend should be registered")
}

#[tokio::test]
async fn listing_needs_the_account_signed_in() {
    let listed: Vec<Backend> = Backend::all()
        .filter(|backend| backend.is_listed())
        .collect();
    assert_eq!(listed.len(), Backend::all().len() - 1);
    assert!(!backend("openrouter").is_listed());

    for backend in listed {
        let refused = backend.listed(None, &Renewal::none()).await;
        assert!(
            matches!(
                refused,
                Err(Error::Keyless(named) | Error::SignedOut(named)) if named == backend
            ),
            "{backend:?} listed without an account: {refused:?}"
        );
    }
}

#[test]
fn unusable_credential_is_rejected_on_read() {
    for raw in [
        json!({"kind": "key"}),
        json!({"kind": "claude-code", "key": "notarealkey"}),
        json!({"kind": "no-such-backend", "tokens": {}}),
        json!({"kind": "claude-code", "tokens": {"email": "somebody@example.com"}}),
    ] {
        assert!(serde_json::from_value::<Credential>(raw).is_err());
    }
}
