use ade_web::{Error, Found, Freshness, Query, SearchKey, Web};
use rikka_net::{Client, Url};
use rikka_test_keyring::TestKeyring;

use crate::support::{Answer, Asked, Site};

const RESULTS: &str = r#"{
    "type": "search",
    "web": { "type": "search", "results": [
        {
            "title": "Rust &amp; Tokio",
            "url": "https://tokio.rs/",
            "description": "An <strong>async</strong> runtime &#x27;for&#x27; Rust",
            "page_age": "2026-12-01T09:30:00",
            "language": "en"
        },
        { "title": "Bare", "url": "https://example.com/" }
    ] }
}"#;

fn limited(code: &str) -> Answer {
    Answer::new(
        429,
        format!(r#"{{"type":"ErrorResponse","error":{{"code":"{code}","detail":"slow down"}}}}"#),
    )
    .header("x-ratelimit-reset", "0, 180000")
}

async fn brave(answer: impl Fn(&Asked, usize) -> Answer + Send + Sync + 'static) -> (Site, Web) {
    let site = Site::open(answer).await;
    let endpoint = Url::parse(&site.at("/search")).expect("address parses");
    let web = Web::builder()
        .client(Client::builder())
        .search_endpoint(endpoint)
        .build();
    (site, web)
}

async fn keep_key() {
    SearchKey::new(" brave-key\n")
        .expect("the key is not blank")
        .keep()
        .await
        .expect("the key should be kept");
}

#[tokio::test(flavor = "multi_thread")]
async fn search_uses_the_kept_key_and_asks_once() {
    let Some(_keyring) = tokio::task::block_in_place(TestKeyring::unlocked) else {
        return;
    };
    let (site, web) = brave(|_, _| Answer::new(200, RESULTS)).await;
    let query = || Query::new("rust  async\nruntime").within(Some(Freshness::Month));

    let error = web.search(query()).await.expect_err("no key is kept");
    assert!(matches!(error, Error::Keyless), "{error}");
    assert!(site.asked().is_empty());

    keep_key().await;
    for _ in 0..2 {
        let found = web.search(query()).await.expect("search should succeed");
        assert_eq!(
            *found,
            [
                Found {
                    title: "Rust & Tokio".to_owned(),
                    address: "https://tokio.rs/".to_owned(),
                    published: Some("2026-12-01".to_owned()),
                    excerpt: "An async runtime 'for' Rust".to_owned(),
                },
                Found {
                    title: "Bare".to_owned(),
                    address: "https://example.com/".to_owned(),
                    published: None,
                    excerpt: String::new(),
                },
            ]
        );
    }
    let [asked] = site.asked().try_into().expect("one request should be sent");
    let asked: Asked = asked;
    assert!(asked.path.starts_with("/search?q=rust+async+runtime&"));
    assert!(asked.path.contains("freshness=pm"));
    assert!(
        asked
            .headers
            .contains(&"x-subscription-token: brave-key".to_owned())
    );

    SearchKey::forget()
        .await
        .expect("the key should be removed");
    let error = SearchKey::kept().await.expect_err("the key is gone");
    assert!(matches!(error, Error::Keyless));
}

#[tokio::test(flavor = "multi_thread")]
async fn passing_limits_are_waited_out_and_lasting_ones_told() {
    let Some(_keyring) = tokio::task::block_in_place(TestKeyring::unlocked) else {
        return;
    };
    keep_key().await;
    let (site, web) = brave(|asked, nth| match asked.path.contains("q=quota") {
        true => limited("QUOTA_LIMITED"),
        false if nth == 1 => limited("RATE_LIMITED"),
        false => Answer::new(200, "{}"),
    })
    .await;

    let found = web
        .search(Query::new("nothing"))
        .await
        .expect("the second try should succeed");
    assert!(found.is_empty());
    assert_eq!(site.asked().len(), 2);

    let error = web
        .search(Query::new("quota"))
        .await
        .expect_err("the quota is spent");
    assert_eq!(
        error.to_string(),
        "the monthly quota of the Brave Search API key is used up; it renews in 3 days"
    );
    assert_eq!(site.asked().len(), 3);
}

#[tokio::test]
async fn wrong_key_is_refused() {
    let (_site, web) = brave(|_, _| {
        Answer::new(
            422,
            r#"{"error":{"code":"SUBSCRIPTION_TOKEN_INVALID","detail":"The provided subscription token is invalid."}}"#,
        )
    })
    .await;
    let key = SearchKey::new("wrong").expect("the key is not blank");
    let error = web.check(&key).await.expect_err("the key is wrong");
    assert!(matches!(error, Error::KeyRefused), "{error}");
}
