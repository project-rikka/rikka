use std::sync::Arc;
use std::sync::atomic::{AtomicU32, Ordering};
use std::time::Duration;

use futures_util::StreamExt;
use rikka_net::{CancelToken, Client, Error, Proxy, RetryPolicy, StatusCode};
use serde::{Deserialize, Serialize};

use crate::support::{Request, response, spawn};

#[derive(Debug, Serialize, Deserialize, PartialEq, Eq)]
struct Greeting {
    message: String,
}

#[tokio::test]
async fn sends_and_reads_json() {
    let url = spawn(|request: Request| {
        assert_eq!(request.method, "POST");
        assert_eq!(request.header("content-type"), Some("application/json"));
        assert_eq!(request.text(), r#"{"message":"ping"}"#);

        Some(response(
            200,
            &[("content-type", "application/json")],
            br#"{"message":"pong"}"#,
        ))
    })
    .await;

    let reply: Greeting = Client::new()
        .post_json(
            &url,
            &Greeting {
                message: "ping".to_owned(),
            },
        )
        .await
        .expect("the round trip succeeds");

    assert_eq!(reply.message, "pong");
}

#[tokio::test]
async fn sends_headers_query_and_authorization() {
    let url = spawn(|request: Request| {
        assert_eq!(request.path, "/search?q=rikka&page=2");
        assert_eq!(request.header("authorization"), Some("Bearer secret"));
        assert_eq!(request.header("x-trace"), Some("42"));
        assert!(
            request
                .header("user-agent")
                .is_some_and(|agent| agent.starts_with("rikka-net/"))
        );
        Some(response(200, &[], b""))
    })
    .await;

    let status = Client::new()
        .get(format!("{url}/search"))
        .query(&[("q", "rikka"), ("page", "2")])
        .bearer_auth("secret")
        .header("x-trace", "42")
        .send()
        .await
        .expect("the request is sent")
        .status();

    assert_eq!(status, StatusCode::OK);
}

#[tokio::test]
async fn retries_transient_status_with_retry_after() {
    let attempts = Arc::new(AtomicU32::new(0));
    let seen = Arc::clone(&attempts);

    let url = spawn(move |_| {
        let attempt = seen.fetch_add(1, Ordering::SeqCst);
        Some(match attempt {
            0 => response(503, &[("retry-after", "0")], b"busy"),
            _ => response(200, &[], b"ready"),
        })
    })
    .await;

    let body = Client::new()
        .get(url)
        .send()
        .await
        .expect("the retry succeeds")
        .text()
        .await
        .expect("the body is read");

    assert_eq!(body, "ready");
    assert_eq!(attempts.load(Ordering::SeqCst), 2);
}

#[tokio::test]
async fn post_is_not_retried_by_default() {
    let attempts = Arc::new(AtomicU32::new(0));
    let seen = Arc::clone(&attempts);

    let url = spawn(move |_| {
        seen.fetch_add(1, Ordering::SeqCst);
        Some(response(503, &[("retry-after", "0")], b"busy"))
    })
    .await;

    let status = Client::new()
        .post(url)
        .text("payload")
        .send()
        .await
        .expect("the response arrives")
        .status();

    assert_eq!(status, StatusCode::SERVICE_UNAVAILABLE);
    assert_eq!(attempts.load(Ordering::SeqCst), 1);
}

#[tokio::test]
async fn retries_dropped_connection() {
    let attempts = Arc::new(AtomicU32::new(0));
    let seen = Arc::clone(&attempts);

    let url = spawn(move |_| {
        let attempt = seen.fetch_add(1, Ordering::SeqCst);
        (attempt > 0).then(|| response(200, &[], b"second time lucky"))
    })
    .await;

    let body = Client::new()
        .get(url)
        .retry(RetryPolicy::new().initial_delay(Duration::from_millis(1)))
        .send()
        .await
        .expect("the retry succeeds")
        .text()
        .await
        .expect("the body is read");

    assert_eq!(body, "second time lucky");
}

#[tokio::test]
async fn cancel_after_head_stops_body() {
    let url = spawn(|_| Some(response(200, &[], b"hello"))).await;
    let cancel = CancelToken::new();

    let answered = Client::new()
        .get(&url)
        .cancel_token(cancel.clone())
        .send()
        .await
        .expect("the head arrives");
    cancel.cancel();

    let mut body = Box::pin(answered.bytes_stream());
    let error = body
        .next()
        .await
        .expect("the stream says why it ended")
        .expect_err("it ended because it was cancelled");
    assert!(error.is_cancelled(), "{error:?}");
}

#[tokio::test]
async fn bounded_read_rejects_oversized_body() {
    let declared = spawn(|_| Some(response(200, &[], b"0123456789"))).await;
    let undeclared =
        spawn(|_| Some(b"HTTP/1.1 200 OK\r\nConnection: close\r\n\r\n0123456789".to_vec())).await;
    let client = Client::new();

    for url in [&declared, &undeclared] {
        let refused = client.get(url).send().await.unwrap().bytes_limited(4).await;
        assert!(
            matches!(refused, Err(Error::TooLarge { limit: 4 })),
            "{url}"
        );

        let read = client
            .get(url)
            .send()
            .await
            .unwrap()
            .bytes_limited(10)
            .await
            .unwrap();
        assert_eq!(&read[..], b"0123456789");
    }
}

#[tokio::test]
async fn whole_reads_refuse_an_endless_body() {
    const PAST_THE_LIMIT: usize = (64 << 20) + 1;
    let url = spawn(|_| {
        let mut answer = b"HTTP/1.1 200 OK\r\nConnection: close\r\n\r\n".to_vec();
        answer.resize(answer.len() + PAST_THE_LIMIT, b' ');
        Some(answer)
    })
    .await;
    let client = Client::new();

    assert!(matches!(
        client.get_bytes(&url).await,
        Err(Error::TooLarge { .. })
    ));
    assert!(matches!(
        client.get_json::<Greeting>(&url).await,
        Err(Error::TooLarge { .. })
    ));
}

#[tokio::test]
async fn errors_and_debug_output_keep_secrets_out() {
    let url = spawn(|_| Some(response(404, &[], b""))).await;
    let request = Client::new()
        .get(format!("{url}/file?signature=hidden"))
        .header("cookie", "session=hidden")
        .header("authorization", "hidden");
    let shown = format!("{request:?}").replace("signature=hidden", "");
    assert!(!shown.contains("hidden"), "{shown}");

    let error = request
        .send()
        .await
        .unwrap()
        .error_for_status()
        .await
        .unwrap_err();
    assert_eq!(
        error.to_string(),
        format!("HTTP 404 Not Found from {url}/file")
    );

    let unreachable = Client::builder()
        .retry(RetryPolicy::never())
        .build()
        .unwrap()
        .get("http://127.0.0.1:1/?token=hidden")
        .send()
        .await
        .unwrap_err();
    assert!(
        !format!("{unreachable:?}").contains("hidden"),
        "{unreachable:?}"
    );
}

#[tokio::test]
async fn public_client_lets_no_proxy_resolve_names() {
    let proxy = spawn(|_| Some(response(200, &[], b"through the proxy"))).await;
    let builder = || {
        Client::builder()
            .retry(RetryPolicy::never())
            .proxy(Proxy::all(&proxy).expect("the proxy's address parses"))
    };
    let internal = "http://intranet.invalid/";
    let proxied = builder().build().expect("the client builds");
    proxied
        .get_text(internal)
        .await
        .expect("the proxy answers for any name");

    let direct = builder()
        .public_addresses_only()
        .build()
        .expect("the client builds");
    direct
        .get_text(internal)
        .await
        .expect_err("the name leads nowhere");
}

#[tokio::test]
async fn public_client_refuses_addresses_off_the_internet() {
    let url = spawn(|_| Some(response(200, &[], b"internal"))).await;
    let port = url.rsplit(':').next().expect("the address names a port");
    let client = Client::builder()
        .public_addresses_only()
        .build()
        .expect("the client builds");

    for host in [
        "127.0.0.1",
        "localhost",
        "2130706433",
        "[::1]",
        "[::ffff:127.0.0.1]",
        "[64:ff9b::7f00:1]",
        "10.0.0.1",
        "100.100.0.1",
        "169.254.169.254",
        "[fd00::1]",
        "0.0.0.0",
    ] {
        let error = client
            .get(format!("http://{host}:{port}/"))
            .send()
            .await
            .expect_err("the address is private");
        assert!(matches!(error, Error::PrivateAddress(_)), "{host}: {error}");
    }

    Client::new()
        .get_text(&url)
        .await
        .expect("other clients reach local servers");
}
