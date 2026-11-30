use rikka_proton_cache::Cache;
use rikka_proton_pass::PassClient;
use rikka_proton_pgp::SymmetricKey;
use rikka_test_proton::{Request, response};

use crate::support::fixture;

const LOGO_PATH: &str = "/core/v4/images/logo";
const DOMAIN: &str = "proton.me";
const PICTURE: &[u8] = b"\x89PNG\r\n\x1a\nlogo";

#[tokio::test(flavor = "multi_thread")]
async fn logo_answers_are_fetched_once_and_cached() {
    let answers = [
        (200, PICTURE, Some(PICTURE)),
        (204, b"".as_slice(), None),
        (
            422,
            br#"{"Code":2001,"Error":"Invalid domain"}"#.as_slice(),
            None,
        ),
    ];

    for (status, body, expected) in answers {
        let fixture = fixture(move |request: &Request| match request.route() {
            ("GET", LOGO_PATH) => Some(response(status, body)),
            _ => None,
        })
        .await;
        let cache = Cache::in_memory(SymmetricKey::generate()).unwrap();
        let client: PassClient = fixture.client.clone().with_cache(cache);

        let fetched = client.logo(DOMAIN).await.unwrap();
        let recalled = client.logo(DOMAIN).await.unwrap();

        assert_eq!(fetched.as_deref(), expected, "status {status}");
        assert_eq!(recalled.as_deref(), expected, "status {status}");
        assert_eq!(fixture.record.count("GET", LOGO_PATH), 1, "status {status}");
        let asked = fixture.record.last("GET", LOGO_PATH);
        assert_eq!(asked.query("Domain"), Some(DOMAIN));
        assert_eq!(asked.query("Size"), Some("64"));
        assert_eq!(asked.query("Mode"), Some("light"));
    }
}
