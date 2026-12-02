use rikka_secrets::{Entry, Secrets};
use rikka_test_keyring::TestKeyring;
use serde::{Deserialize, Serialize};

#[derive(Debug, PartialEq, Eq, Serialize, Deserialize)]
struct Tokens {
    access: String,
    refresh: Option<String>,
}

fn account(name: &str) -> Entry {
    Entry::new("os.rikka.Test").attribute("account", name)
}

#[test]
fn stored_json_reads_back_and_replaces() {
    let Some(_keyring) = TestKeyring::unlocked() else {
        return;
    };
    let secrets = zbus::block_on(Secrets::connect()).expect("client connects");
    let first = Tokens {
        access: "notarealtoken".to_owned(),
        refresh: Some("notarealrefresh".to_owned()),
    };
    let renewed = Tokens {
        access: "renewed".to_owned(),
        refresh: None,
    };

    zbus::block_on(secrets.store_json(&account("json"), "Test sign-in", &first)).expect("stores");
    zbus::block_on(secrets.store_json(&account("json"), "Test sign-in", &renewed))
        .expect("replaces");

    let read: Tokens = zbus::block_on(secrets.lookup_json(&account("json")))
        .expect("lookup runs")
        .expect("tokens are found");
    assert_eq!(read, renewed);
    let found = zbus::block_on(secrets.search(&Entry::new("os.rikka.Test"))).expect("search runs");
    assert_eq!(
        found
            .iter()
            .filter(|found| found.attributes.get("account").map(String::as_str) == Some("json"))
            .count(),
        1
    );
}
