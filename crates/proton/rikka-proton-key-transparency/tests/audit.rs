use rikka_proton_account::AddressId;
use rikka_proton_key_transparency::{Error, Failure};
use serde_json::json;

use crate::support::{NOW, absent, api, transparency};
use rikka_test_proton::response;

#[tokio::test]
async fn published_key_lists_await_inclusion() {
    let api = api(|request| match request.route() {
        ("GET", "/core/v4/keys/signedkeylists") if request.query.contains("AfterRevision=4") => response(
            200,
            json!({
                "Code": 1000,
                "SignedKeyLists": [
                    {"Data": "[]", "Signature": "older", "Revision": 4, "MinEpochID": 80},
                    {"Data": "[\"published\"]", "Signature": "new", "Revision": 5, "ExpectedMinEpochID": 90}
                ]
            })
            .to_string(),
        ),
        _ => absent(),
    })
    .await;
    let transparency = transparency(api);
    let address = AddressId::from("address");

    transparency
        .record_published(&address, "self@proton.test", Some(4), "[\"published\"]")
        .await
        .unwrap();
    let state = transparency.state();
    let [pending] = state.pending() else {
        panic!("expected one pending key list");
    };
    assert_eq!(pending.address_id(), Some(&address));
    assert_eq!(pending.revision(), 5);
    assert_eq!(pending.expected_min_epoch_id(), 90);
    assert_eq!(pending.created_at(), NOW);

    let unknown = transparency
        .record_published(&address, "self@proton.test", Some(4), "[\"unknown\"]")
        .await;
    assert!(matches!(
        unknown,
        Err(Error::Failed(Failure::PublishedKeyListNotFound))
    ));
}
