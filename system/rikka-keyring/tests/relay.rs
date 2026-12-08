use std::collections::HashMap;
use std::path::Path;

use rikka_private_bus::{Error, PrivateBus};
use rikka_secrets::{Entry, Secrets};
use rikka_test_keyring::TestKeyring;
use tempfile::TempDir;
use zbus::zvariant::OwnedObjectPath;

const KEYRING: &str = env!("CARGO_BIN_EXE_rikka-keyring");

const SCHEMA: &str = "sh.rikka.Test.MachineBus";

const NAME: &str = "machine";

const SECRET: &[u8] = b"read by a program on the machine's bus";

const INSTALLED_SERVICE: &str =
    "[D-BUS Service]\nName=org.freedesktop.secrets\nExec=/nonexistent/installed-keyring\n";

fn programs(folder: &Path) -> std::path::PathBuf {
    let programs = folder.join("programs");
    let bin = programs.join("bin");
    let services = programs.join("share/dbus-1/services");
    for created in [&bin, &services] {
        std::fs::create_dir_all(created).expect("a programs folder should be created");
    }
    let keyring = std::fs::canonicalize(KEYRING).expect("the keyring program should be built");
    std::os::unix::fs::symlink(keyring, bin.join("rikka-keyring"))
        .expect("the keyring program should be linked");
    std::fs::write(
        services.join("org.freedesktop.secrets.service"),
        INSTALLED_SERVICE,
    )
    .expect("an installed keyring service should be written");
    programs
}

#[test]
fn a_private_bus_reaches_the_persons_keyring_through_an_activated_relay() {
    let Some(keyring) = TestKeyring::unlocked() else {
        return;
    };
    let scratch = TempDir::new().expect("a scratch folder should be created");
    let started = PrivateBus::builder(scratch.path().join("bus"))
        .programs(programs(scratch.path()))
        .keyring_bus(keyring.address())
        .start();
    let bus = match started {
        Ok(bus) => bus,
        Err(error @ Error::Missing(_)) => {
            eprintln!("bus test skipped: {error}");
            return;
        }
        Err(error) => panic!("the private bus should start: {error}"),
    };
    unsafe {
        std::env::set_var("DBUS_SESSION_BUS_ADDRESS", bus.address());
    }

    zbus::block_on(async {
        let secrets = Secrets::shared()
            .await
            .expect("the keyring should open on the private bus");
        let entry = Entry::new(SCHEMA).attribute("name", NAME);
        secrets
            .store(&entry, "Machine", SECRET)
            .await
            .expect("a secret should be stored from the private bus");
        let found = secrets
            .lookup(&entry)
            .await
            .expect("a secret should be looked up from the private bus")
            .expect("the stored secret should be found");
        assert_eq!(found.expose(), SECRET);

        let person = zbus::connection::Builder::address(keyring.address())
            .expect("the keyring's bus address should parse")
            .build()
            .await
            .expect("the keyring's bus should be reachable");
        let service = zbus::Proxy::new(
            &person,
            "org.freedesktop.secrets",
            "/org/freedesktop/secrets",
            "org.freedesktop.Secret.Service",
        )
        .await
        .expect("the person's keyring should be reachable");
        let (unlocked, _): (Vec<OwnedObjectPath>, Vec<OwnedObjectPath>) = service
            .call("SearchItems", &(HashMap::from([("name", NAME)]),))
            .await
            .expect("the person's keyring should be searched");
        assert_eq!(
            unlocked.len(),
            1,
            "the secret should be in the person's keyring"
        );
    });
}
