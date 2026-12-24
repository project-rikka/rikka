use twitter_juicebox::{Configuration, Error, recover};

use crate::fake_realm::{FakeRealms, PIN};

fn block_on<T>(future: impl Future<Output = T>) -> T {
    tokio::runtime::Builder::new_current_thread()
        .build()
        .expect("a runtime")
        .block_on(future)
}

const SECRET: &[u8] = b"identity and signing keys, sixty-four bytes of them for the test.";

#[test]
fn the_configuration_sorts_realms_and_matches_tokens() {
    let realms = FakeRealms::register(SECRET);
    let configuration = Configuration::from_x(&realms.configuration_json(), &realms.tokens())
        .expect("a configuration");
    let ids: Vec<u8> = configuration
        .realms
        .iter()
        .map(|realm| realm.id[0])
        .collect();
    assert_eq!(ids, vec![1, 2, 3]);
    assert_eq!(configuration.realms[0].address, "https://realm-1.test/");
    assert_eq!(configuration.realms[0].token, "token-1");
    assert_eq!(configuration.recover_threshold, 2);
    assert!(configuration.fast_pin_hashing);
    assert!(Configuration::from_x(&realms.configuration_json(), &Default::default()).is_err());
    let garbled = realms
        .configuration_json()
        .replacen("01010101", "0\u{3042}\u{3042}0", 1);
    assert!(garbled.contains('\u{3042}'));
    assert!(Configuration::from_x(&garbled, &realms.tokens()).is_err());
}

#[test]
fn the_right_pin_recovers_the_secret_from_a_threshold_of_realms() {
    let realms = FakeRealms::register(SECRET);
    let configuration = Configuration::from_x(&realms.configuration_json(), &realms.tokens())
        .expect("a configuration");
    let secret = block_on(recover(&realms, &configuration, PIN)).expect("the secret");
    assert_eq!(secret.as_slice(), SECRET);
    let requests = realms.requests.lock().expect("a lock");
    assert_eq!(requests.len(), 9);
    assert!(requests.iter().all(|sent| sent.url.ends_with(".test/req")));
}

#[test]
fn a_wrong_pin_reports_the_remaining_guesses() {
    let realms = FakeRealms::register(SECRET);
    let configuration = Configuration::from_x(&realms.configuration_json(), &realms.tokens())
        .expect("a configuration");
    match block_on(recover(&realms, &configuration, b"0000")) {
        Err(Error::WrongPin { guesses_remaining }) => assert!(guesses_remaining < 10),
        other => panic!("expected a wrong pin, got {other:?}"),
    }
}

#[test]
fn refused_tokens_surface_as_invalid_auth() {
    let realms = FakeRealms::register(SECRET);
    let tokens = realms
        .tokens()
        .into_keys()
        .map(|id| (id, "stale".to_owned()))
        .collect();
    let configuration =
        Configuration::from_x(&realms.configuration_json(), &tokens).expect("a configuration");
    assert_eq!(
        block_on(recover(&realms, &configuration, PIN)).map(|secret| secret.len()),
        Err(Error::InvalidAuth)
    );
}
