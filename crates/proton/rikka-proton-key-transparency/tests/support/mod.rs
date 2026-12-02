pub(crate) mod tree;

use rikka_proton_api::Api;
use rikka_proton_key_transparency::{KeyTransparency, LogLists, Realm};
use rikka_proton_pgp::{Clock, Pgp, PrivateKey};
use rikka_test_certificate_transparency::serving;
use rikka_test_proton::{Request, ResponseFuture, builder, response, serve};

pub(crate) const NOW: u64 = 1_789_948_800;
const LOG_LIST_PUBLISHED: &str = "2026-09-20T00:00:00Z";
pub(crate) async fn api<H>(handler: H) -> Api
where
    H: Fn(Request) -> ResponseFuture + Send + Sync + 'static,
{
    builder(&serve(handler).await).retries(0).build().unwrap()
}

pub(crate) fn absent() -> ResponseFuture {
    response(422, r#"{"Code":2501,"Error":"Not found"}"#)
}

pub(crate) fn pgp() -> Pgp {
    Pgp::with_clock(Clock::fixed(NOW))
}

pub(crate) fn log_lists() -> LogLists {
    serving(LOG_LIST_PUBLISHED)
}

pub(crate) fn transparency(api: Api) -> KeyTransparency {
    KeyTransparency::builder(api)
        .pgp(pgp())
        .realm(Realm::production())
        .log_lists(log_lists())
        .build()
}

pub(crate) fn new_key(email: &str) -> PrivateKey {
    pgp()
        .generate_key()
        .user_id("tester", email)
        .generate()
        .unwrap()
}
