use google_locker::{Error, Keyfile, PASSPHRASE_LEAST, Placement};

use crate::support::PASSPHRASE;

const COMPOSED: &str = "がぎぐげご パスフレーズ";
const DECOMPOSED: &str =
    "か\u{3099}き\u{3099}く\u{3099}け\u{3099}こ\u{3099} ハ\u{309a}スフレース\u{3099}";

#[test]
fn a_stored_keyfile_opens_with_its_passphrase_only() {
    let (keyfile, key) = Keyfile::create(COMPOSED).unwrap();
    let stored = Keyfile::decode(keyfile.encode().unwrap().as_bytes()).unwrap();
    let at = Placement {
        item: "item",
        parent: "parent",
    };
    let sealed = key.seal_name(at, "plan.pdf");

    let unlocked = stored
        .unlock(DECOMPOSED)
        .expect("the same passphrase in NFD");
    assert_eq!(unlocked.id(), key.id());
    assert_eq!(unlocked.open_name(at, &sealed).unwrap(), "plan.pdf");
    assert!(matches!(
        stored.unlock("wrong passphrase!!"),
        Err(Error::Refused)
    ));
}

#[test]
fn a_new_passphrase_replaces_the_old_one_and_keeps_the_key() {
    let (keyfile, key) = Keyfile::create(PASSPHRASE).unwrap();
    let renewed = keyfile.rewrap(&key, "a brand new passphrase").unwrap();

    assert_eq!(renewed.id().unwrap(), key.id());
    assert!(matches!(renewed.unlock(PASSPHRASE), Err(Error::Refused)));
    assert_eq!(
        renewed.unlock("a brand new passphrase").unwrap().id(),
        key.id()
    );
}

#[test]
fn weak_passphrases_and_hostile_keyfiles_are_refused() {
    let short = "x".repeat(PASSPHRASE_LEAST - 1);
    assert!(matches!(
        Keyfile::create(&short),
        Err(Error::Short {
            least: PASSPHRASE_LEAST
        })
    ));

    let (keyfile, _) = Keyfile::create(PASSPHRASE).unwrap();
    let mut document: serde_json::Value = serde_json::from_str(&keyfile.encode().unwrap()).unwrap();
    document["content"]["kdf"]["memory_kib"] = serde_json::json!(16 * 1024 * 1024);
    let hostile = Keyfile::decode(document.to_string().as_bytes()).unwrap();
    assert!(matches!(hostile.unlock(PASSPHRASE), Err(Error::Keyfile(_))));

    let mut document: serde_json::Value = serde_json::from_str(&keyfile.encode().unwrap()).unwrap();
    document["content"]["kdf"]["passes"] = serde_json::json!(4);
    let weakened = Keyfile::decode(document.to_string().as_bytes()).unwrap();
    assert!(matches!(weakened.unlock(PASSPHRASE), Err(Error::Refused)));
}
