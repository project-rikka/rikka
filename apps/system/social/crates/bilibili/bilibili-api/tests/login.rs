use bilibili_api::{Mid, Poll, refresh_csrf};
use serde_json::json;

#[test]
fn poll_codes_map_to_steps() {
    let cases = [
        (86039, Poll::Waiting),
        (86090, Poll::Scanned),
        (86038, Poll::Expired),
    ];
    for (code, expected) in cases {
        let body = json!({ "code": code, "message": "", "data": null });
        assert_eq!(Poll::from_body(&body, 0).expect("a known code"), expected);
    }
    assert!(Poll::from_body(&json!({ "code": -3, "message": "bad key" }), 0).is_err());
}

#[test]
fn confirmed_poll_carries_cookies_and_tokens() {
    let body = super::data("tv_poll.json");
    let Poll::Confirmed(credentials) = Poll::from_body(&body, 1_000).expect("the answer parses")
    else {
        panic!("the poll is confirmed");
    };
    assert_eq!(credentials.mid(), Some(Mid::new(10086)));
    assert_eq!(credentials.csrf(), Some("csrf-token"));
    let tokens = credentials.tokens.expect("the answer carries tokens");
    assert_eq!(tokens.access, "access");
    assert_eq!(tokens.expires_at, 1_000 + 15_552_000);
}

#[test]
fn refresh_csrf_is_read_from_the_correspond_page() {
    let html =
        r#"<html><body><div id="1-name">b0cc8411ded2f9db2cff2edb3123acac</div></body></html>"#;
    assert_eq!(
        refresh_csrf(html).as_deref(),
        Some("b0cc8411ded2f9db2cff2edb3123acac")
    );
    assert_eq!(refresh_csrf("<html></html>"), None);
}
