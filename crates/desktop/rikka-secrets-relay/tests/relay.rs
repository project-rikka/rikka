use std::collections::HashMap;

use rikka_secrets::{Entry, Secrets};
use rikka_secrets_protocol::WireSecret;
use rikka_secrets_protocol::names::{
    BUS_NAME, ITEM_INTERFACE, KEYRING_INTERFACE, SERVICE_INTERFACE, SERVICE_PATH,
};
use rikka_secrets_relay::SecretsRelay;
use rikka_test_bus::PrivateBus;
use rikka_test_keyring::TestKeyring;
use zbus::Connection;
use zbus::zvariant::{OwnedObjectPath, OwnedValue, Value};

const SCHEMA: &str = "sh.rikka.Test.Relay";
const NAME: &str = "relayed";
const SECRET: &[u8] = b"kept by the person's keyring";

struct Relayed {
    relay: SecretsRelay,
    bus: PrivateBus,
}

fn relayed() -> Option<Relayed> {
    let keyring = TestKeyring::unlocked()?;
    let bus = PrivateBus::start()?;
    let relay = zbus::block_on(async {
        let person = zbus::connection::Builder::address(keyring.address())?
            .build()
            .await?;
        let machine = zbus::connection::Builder::address(bus.address())?
            .build()
            .await?;
        SecretsRelay::start(person, machine).await
    })
    .expect("the relay should start");
    Some(Relayed { relay, bus })
}

async fn client() -> Connection {
    zbus::connection::Builder::session()
        .expect("the relayed bus should be the session bus")
        .build()
        .await
        .expect("a client should connect to the relayed bus")
}

#[test]
fn secrets_round_trip_through_the_relay() {
    let Some(_relayed) = relayed() else {
        return;
    };
    zbus::block_on(async {
        let secrets = Secrets::shared()
            .await
            .expect("the relayed keyring should open");
        let entry = Entry::new(SCHEMA).attribute("name", NAME);
        secrets
            .store(&entry, "Relayed", SECRET)
            .await
            .expect("a secret should be stored through the relay");
        let found = secrets
            .lookup(&entry)
            .await
            .expect("a secret should be looked up through the relay")
            .expect("the stored secret should be found");
        assert_eq!(found.expose(), SECRET);

        let client = client().await;
        let service = zbus::Proxy::new(&client, BUS_NAME, SERVICE_PATH, SERVICE_INTERFACE)
            .await
            .expect("the service should be reachable");
        let (_, session): (OwnedValue, OwnedObjectPath) = service
            .call("OpenSession", &("plain", Value::from("")))
            .await
            .expect("a session should open through the relay");
        let (unlocked, _): (Vec<OwnedObjectPath>, Vec<OwnedObjectPath>) = service
            .call("SearchItems", &(HashMap::from([("name", NAME)]),))
            .await
            .expect("items should be searched through the relay");
        let item = unlocked.first().expect("the stored item should be found");
        let item = zbus::Proxy::new(&client, BUS_NAME, item.as_str(), ITEM_INTERFACE)
            .await
            .expect("the item should be reachable");
        let secret: WireSecret = item
            .call("GetSecret", &(&session,))
            .await
            .expect("a single-structure reply should keep its signature");
        assert_eq!(secret.value, SECRET);
    });
}

#[test]
fn only_the_secret_service_is_relayed() {
    let Some(_relayed) = relayed() else {
        return;
    };
    zbus::block_on(async {
        let client = client().await;
        let keyring = zbus::Proxy::new(&client, BUS_NAME, SERVICE_PATH, KEYRING_INTERFACE)
            .await
            .expect("the keyring path should be reachable");
        let properties = zbus::fdo::PropertiesProxy::builder(&client)
            .destination(BUS_NAME)
            .and_then(|proxy| proxy.path(SERVICE_PATH))
            .expect("the properties proxy should be described")
            .build()
            .await
            .expect("the properties proxy should be reachable");

        let reset = keyring
            .call::<_, _, ()>("Reset", &())
            .await
            .map_err(zbus::fdo::Error::from);
        let state = properties
            .get(
                KEYRING_INTERFACE
                    .try_into()
                    .expect("a valid interface name"),
                "State",
            )
            .await;
        for refused in [reset.map(drop), state.map(drop)] {
            assert!(
                matches!(refused, Err(zbus::fdo::Error::AccessDenied(_))),
                "the keyring's own interface should be refused, got {refused:?}"
            );
        }
    });
}

#[test]
fn the_relay_closes_when_the_relayed_bus_goes_away() {
    let Some(Relayed { mut relay, bus }) = relayed() else {
        return;
    };
    drop(bus);
    zbus::block_on(relay.closed());
}
