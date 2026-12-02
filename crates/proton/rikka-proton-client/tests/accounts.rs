use std::sync::Arc;

use rikka_proton_client::Error;
use rikka_proton_pgp::SymmetricKey;

use crate::support::{TestAccount, accounts, builder, signed_in};
use rikka_test_proton::{Request, not_found, serve};

#[tokio::test(flavor = "multi_thread")]
async fn rejects_account_list_with_wrong_key() {
    let alice = Arc::new(TestAccount::new("alice", "alice@proton.test"));
    let address = {
        let alice = Arc::clone(&alice);
        serve(move |request: Request| alice.respond(&request).unwrap_or_else(not_found)).await
    };
    let root = tempfile::tempdir().unwrap();
    let book = accounts(&address, root.path(), SymmetricKey::generate()).await;
    signed_in(&book, &alice).await;

    let refused = builder(&address)
        .accounts(root.path(), SymmetricKey::generate())
        .await
        .unwrap_err();
    assert!(matches!(refused, Error::InvalidAccountList(_)), "{refused}");
}
