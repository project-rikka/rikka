use windows_umu_database::{Store, UmuId};

use crate::support;

#[test]
fn umu_id_lists_every_store_of_a_game() {
    let database = support::database();
    let id: UmuId = "umu-271590".parse().expect("valid");
    let stores: Vec<Store> = database
        .by_umu_id(&id)
        .map(|record| record.store.clone())
        .collect();
    assert_eq!(stores, [Store::Egs, Store::None]);
    let unknown: UmuId = "umu-999".parse().expect("valid");
    assert_eq!(database.by_umu_id(&unknown).count(), 0);
}

#[test]
fn store_and_codename_find_one_record() {
    let database = support::database();
    let cases = [
        (Store::Egs, "Catnip", Some("Borderlands 3")),
        (Store::Egs, " catnip ", Some("Borderlands 3")),
        (Store::Gog, "1456460669", Some("Baldur's Gate 3")),
        (Store::Gog, "Catnip", None),
        (Store::Egs, "unknown", None),
    ];
    for (store, codename, title) in cases {
        let found = database.by_codename(&store, codename);
        assert_eq!(
            found.map(|record| record.title.as_str()),
            title,
            "{store} {codename}"
        );
    }
}
