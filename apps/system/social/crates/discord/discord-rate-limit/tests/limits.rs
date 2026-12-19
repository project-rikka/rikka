use std::collections::HashMap;
use std::time::{Duration, Instant};

use discord_rate_limit::{Headers, Limiter, Route, Scope, Throttle};

fn window(remaining: u32, reset_after: u64) -> Headers {
    Headers {
        bucket: None,
        remaining: Some(remaining),
        reset_after: Some(Duration::from_secs(reset_after)),
        scope: Scope::Route,
    }
}

#[test]
fn exhausted_window_waits_until_reset() {
    let route = Route::new("POST", "/channels/1/messages");
    let mut limiter = Limiter::default();
    let start = Instant::now();
    assert_eq!(limiter.take(&route, start), None);
    limiter.record(&route, &window(1, 2), start);
    assert_eq!(limiter.take(&route, start), None);
    assert_eq!(limiter.take(&route, start), Some(Duration::from_secs(2)));
    let later = start + Duration::from_secs(1);
    assert_eq!(limiter.take(&route, later), Some(Duration::from_secs(1)));
    assert_eq!(limiter.take(&route, start + Duration::from_secs(2)), None);
}

#[test]
fn responses_read_into_headers_and_throttles() {
    let headers: HashMap<&str, &str> = [
        ("x-ratelimit-bucket", "abcd"),
        ("x-ratelimit-remaining", "4"),
        ("x-ratelimit-reset-after", "1.5"),
    ]
    .into();
    let read = Headers::read(|name| headers.get(name).copied());
    assert_eq!(read.bucket.as_deref(), Some("abcd"));
    assert_eq!(read.remaining, Some(4));
    assert_eq!(read.reset_after, Some(Duration::from_millis(1500)));
    assert_eq!(read.scope, Scope::Route);

    let cases: [(Scope, &[u8], Throttle); 4] = [
        (
            Scope::Route,
            br#"{"retry_after": 0.25, "global": false}"#,
            Throttle {
                retry_after: Duration::from_millis(250),
                scope: Scope::Route,
            },
        ),
        (
            Scope::Route,
            br#"{"retry_after": 2, "global": true}"#,
            Throttle {
                retry_after: Duration::from_secs(2),
                scope: Scope::Global,
            },
        ),
        (
            Scope::Global,
            br#"{"retry_after": -1}"#,
            Throttle {
                retry_after: Duration::ZERO,
                scope: Scope::Global,
            },
        ),
        (
            Scope::Route,
            b"<html>",
            Throttle {
                retry_after: Duration::from_secs(1),
                scope: Scope::Route,
            },
        ),
    ];
    for (scope, body, expected) in cases {
        let headers = Headers {
            scope,
            ..Headers::default()
        };
        assert_eq!(Throttle::read(&headers, body), expected);
    }
}
