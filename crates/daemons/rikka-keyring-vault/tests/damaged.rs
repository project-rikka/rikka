use rikka_keyring_vault::{Attributes, Keyring, NewItem, Opener};
use rikka_test_property::Property;

const PASSWORD: &[u8] = b"correct horse battery staple";

#[test]
fn damaged_keyrings_are_refused_or_read_whole() {
    let folder = tempfile::tempdir().expect("temp folder");
    let path = folder.path().join("login.keyring");
    let mut keyring =
        Keyring::create(&path, "Login", Opener::Password(PASSWORD)).expect("keyring is created");
    keyring
        .store(
            NewItem {
                label: "sign-in",
                attributes: Attributes::new(),
                content_type: "text/plain",
                secret: b"secret",
            },
            true,
        )
        .expect("item is stored");
    drop(keyring);
    let whole = std::fs::read(&path).expect("the keyring reads");
    Property::new().cases(64).check(
        |source| source.damage(&whole),
        |damaged| {
            std::fs::write(&path, &damaged.0).expect("the keyring is written");
            let Ok(Some(mut keyring)) = Keyring::open(&path) else {
                return;
            };
            if let Ok(true) = keyring.unlock(Opener::Password(PASSWORD)) {
                let items = keyring
                    .items()
                    .expect("an unlocked keyring lists its items");
                assert_eq!(items.len(), 1);
                assert_eq!(items[0].label(), "sign-in");
            }
        },
    );
}
