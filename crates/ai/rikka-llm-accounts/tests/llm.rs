use futures_util::StreamExt;
use rikka_llm::{Effort, ModelInfo};
use rikka_llm_accounts::{Account, Credential, Error, Llm, Selection};
use rikka_settings::Store;
use rikka_test_keyring::TestKeyring;

use crate::support::{Desk, backend};

const LISTED_AT: u64 = 1_800_000_000;

fn account(llm: &Llm, id: &str) -> Account {
    llm.account(backend(id).into())
        .cloned()
        .expect("every backend should have an account")
}

fn ids(models: &[ModelInfo]) -> Vec<&str> {
    models.iter().map(ModelInfo::id).collect()
}

fn listing(backends: &[(&str, &[(&str, bool)])]) -> String {
    let mut text = String::new();
    for (backend, models) in backends {
        text.push_str(&format!(
            "[[listings]]\nbackend = \"{backend}\"\nlisted = {LISTED_AT}\n\n"
        ));
        for (id, superseded) in *models {
            text.push_str(&format!(
                "[[listings.models]]\nid = \"{id}\"\nname = \"Named {id}\"\ncontext = 1000000\n\
                 output = 128000\nvision = true\nefforts = [\"low\", \"high\"]\n\
                 superseded = {superseded}\n\n"
            ));
        }
    }
    text
}

#[test]
fn setup_round_trips() {
    let desk = Desk::fresh();
    let Some(mut llm) = desk.load() else {
        return;
    };
    let credential: Credential = serde_json::from_str(
        r#"{"kind":"claude-code","tokens":{"access_token":"notarealtoken",
            "refresh_token":"notarealtoken","email":"somebody@example.com",
            "organization_name":"Example"}}"#,
    )
    .expect("credential should deserialize");
    let picked = serde_json::from_str(
        r#"{"id":"anthropic/claude-opus-5","name":"Claude Opus 5","context":1000000,
            "output":128000,"vision":true,"tools":true,"efforts":["low","high"],
            "price":{"input":5.0,"output":25.0,"cache_read":0.5,"cache_write":6.25}}"#,
    )
    .expect("picked model should parse");

    llm.set_credential(backend("claude-code"), credential);
    desk.write_settings(&listing(&[("claude-code", &[("claude-opus-5-5", false)])]));
    let mut llm = desk.load().expect("the keyring kept running");
    llm.set_model(backend("claude-code").into(), "claude-opus-5-5");
    llm.set_api_key(backend("openrouter").into(), "notarealkey");
    llm.add_model(backend("openrouter").into(), picked);
    llm.set_model(backend("openrouter").into(), "anthropic/claude-opus-5");
    llm.select_account(backend("openrouter").into());
    llm.set_effort(Effort::Low);
    llm.set_language("Japanese");

    let read = desk.load().expect("the keyring kept running");
    let claude = account(&read, "claude-code");
    assert_eq!(claude.model(), "claude-opus-5-5");
    assert_eq!(ids(claude.models()), ["claude-opus-5-5"]);
    assert_eq!(claude.identity(), "somebody@example.com · Example");
    let routed = read.selected_account().expect("account should be selected");
    assert_eq!(routed.backend(), Some(backend("openrouter")));
    assert_eq!(routed.stored_key(), "notarealkey");
    let model = routed.model_info().expect("account should offer its model");
    assert_eq!(model.name(), "Claude Opus 5");
    assert_eq!(model.price().map(|price| price.input), Some(5.0));
    assert_eq!(read.effort(), Effort::Low);
    assert_eq!(read.reply_language(), "Japanese");
    assert_eq!(
        read.accounts().len(),
        rikka_llm_accounts::Backend::all().len()
    );
    let settings = desk.settings_text();
    for secret in ["notarealkey", "notarealtoken"] {
        assert!(!settings.contains(secret), "{secret} reached the settings");
    }
}

#[test]
fn missing_account_has_no_fallback() {
    let desk = Desk::fresh();
    let Some(mut llm) = desk.load() else {
        return;
    };
    assert!(matches!(llm.connect(), Err(Error::Unconfigured)));

    llm.set_api_key(backend("anthropic").into(), "notarealkey");
    llm.select_account(backend("anthropic").into());
    let selection = Selection::new(backend("codex"), "gpt-5.3-codex", Effort::High);
    assert!(matches!(
        selection.connect(&llm),
        Err(Error::SignedOut(signed_out)) if signed_out == backend("codex").label()
    ));

    llm.set_credential(backend("codex"), Credential::keyed("notarealkey"));
    let codex = account(&llm, "codex");
    assert!(codex.credential().is_none());
    assert!(!codex.is_ready());
}

#[test]
fn listed_models_are_never_preferences() {
    let desk = Desk::fresh();
    if desk.load().is_none() {
        return;
    }
    desk.write_settings(&listing(&[("claude-code", &[("claude-opus-5-5", false)])]));
    let mut llm = desk.load().expect("the keyring kept running");
    llm.set_model(backend("claude-code").into(), "claude-opus-5-5");
    rikka_settings::flush_pending_writes();

    let store = Store::open(Llm::schema()).expect("the settings could be read");
    let preferences: Vec<String> = Llm::schema()
        .keys()
        .iter()
        .filter(|key| key.is_preference())
        .filter_map(|key| store.user_values().get(key.name()))
        .map(ToString::to_string)
        .collect();
    assert!(
        preferences
            .iter()
            .any(|value| value.contains("claude-opus-5-5")),
        "the chosen model is a preference: {preferences:?}"
    );
    assert!(
        !preferences
            .iter()
            .any(|value| value.contains("Named claude-opus-5-5")),
        "the listing stays out of the preferences: {preferences:?}"
    );

    let read = desk.load().expect("the keyring kept running");
    assert_eq!(
        ids(account(&read, "claude-code").models()),
        ["claude-opus-5-5"],
        "the listing is still kept"
    );
}

#[test]
fn accounts_come_back_once_the_keyring_opens() {
    let desk = Desk::fresh();
    let Some(mut llm) = desk.load() else {
        return;
    };
    llm.set_api_key(backend("anthropic").into(), "notarealkey");
    let keyring = TestKeyring::unlocked().expect("the keyring kept running");
    keyring.lock();

    let mut early = Llm::load();
    assert!(early.unavailable().is_some());
    assert!(!account(&early, "anthropic").is_ready());

    let mut changes = std::pin::pin!(early.keyring_changes());
    rikka_worker::block_on(changes.next()).expect("the keyring is followed");
    keyring.unlock();
    rikka_worker::block_on(changes.next()).expect("the keyring tells that it opened");
    early.reload();
    assert_eq!(early.unavailable(), None);
    assert!(account(&early, "anthropic").is_ready());
}
