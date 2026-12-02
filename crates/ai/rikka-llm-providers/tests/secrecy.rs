use rikka_llm::{Model, ModelInfo};
use rikka_llm_providers::{Backend, Credential, Renewal};
use serde_json::json;

const SECRET: &str = "notarealtoken";

fn assert_unspoken(model: &Model) {
    let logged = format!("{model:?}");
    assert!(!logged.contains(SECRET), "a credential reached a log");
}

#[test]
fn account_debug_hides_tokens() {
    let tokens = json!({
        "access_token": SECRET,
        "refresh_token": SECRET,
        "api_key": SECRET,
        "key": SECRET,
        "token_endpoint": "https://auth.example.com/oauth/token",
        "email": "somebody@example.com",
    });
    let mut connected = 0;
    for backend in Backend::all().filter(|backend| backend.is_subscription()) {
        let credential: Credential =
            serde_json::from_value(json!({ "kind": backend.id(), "tokens": tokens }))
                .unwrap_or_else(|error| panic!("{backend:?} cannot read its tokens: {error}"));
        assert!(!format!("{credential:?}").contains(SECRET));

        let model = ModelInfo::new("a-model", "A model", 200_000, 64_000);
        if let Ok(model) = backend.connect(Some(&credential), &model, &Renewal::none()) {
            assert_unspoken(&model);
            connected += 1;
        }
    }
    assert!(connected > 0, "no account could be connected");
}
