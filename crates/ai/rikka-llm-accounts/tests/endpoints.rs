use rikka_llm::{Effort, ModelInfo};
use rikka_llm_accounts::{Endpoint, EndpointCredentials, Header, Wire};

use crate::support::Desk;

const KEY: &str = "notarealkey";
const SECRET: &str = "notarealtoken";

fn credentials() -> EndpointCredentials {
    let header = Header::new("cf-access-client-secret", SECRET).expect("header should be valid");
    EndpointCredentials::new(KEY, vec![header])
}

fn model(id: &str) -> ModelInfo {
    ModelInfo::new(id, id, 40_960, 8_192)
        .with_vision(true)
        .with_efforts(vec![Effort::Low, Effort::High])
}

#[test]
fn endpoints_round_trip_with_secrets_in_the_keyring() {
    let desk = Desk::fresh();
    let Some(mut llm) = desk.load() else {
        return;
    };
    let ollama = llm.add_endpoint(
        "Ollama",
        Endpoint::new("http://127.0.0.1:11434", Wire::Completions)
            .expect("address should be accepted"),
        credentials(),
    );
    let gateway = llm.add_endpoint(
        "Gateway",
        Endpoint::new("https://gateway.example/openai/v1", Wire::Responses)
            .expect("address should be accepted"),
        EndpointCredentials::default(),
    );
    llm.add_model(ollama, model("qwen3:8b"));
    llm.set_model(ollama, "qwen3:8b");
    llm.add_model(gateway, model("gpt-oss-120b"));
    llm.select_account(ollama);

    let read = desk.load().expect("the keyring kept running");
    let kept = read.account(ollama).expect("the endpoint should be kept");
    assert_eq!(kept.label(), "Ollama");
    let endpoint = kept.endpoint().expect("the account is an endpoint");
    assert_eq!(endpoint.base(), "http://127.0.0.1:11434/v1");
    assert_eq!(endpoint.wire(), Wire::Completions);
    assert_eq!(kept.endpoint_credentials(), Some(&credentials()));
    let info = kept.model_info().expect("the chosen model should be kept");
    assert_eq!(info.context(), 40_960);
    assert!(info.vision());
    assert_eq!(info.efforts(), [Effort::Low, Effort::High]);
    assert_eq!(
        read.account(gateway)
            .and_then(|account| account.endpoint())
            .map(Endpoint::wire),
        Some(Wire::Responses)
    );
    assert_eq!(
        read.selected_account().map(|account| account.id()),
        Some(ollama)
    );

    let settings = desk.settings_text();
    assert!(settings.contains("127.0.0.1:11434"));
    for secret in [KEY, SECRET] {
        assert!(!settings.contains(secret), "{secret} reached the settings");
    }
}
