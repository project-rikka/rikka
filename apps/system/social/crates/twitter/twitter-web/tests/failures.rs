use std::time::Duration;

use serde_json::json;
use twitter_core::Error;
use twitter_web::{graphql_failure, status_failure};

#[test]
fn status_failures_map_api_codes() {
    let cases = [
        (
            401,
            r#"{"errors":[{"code":32,"message":"Could not authenticate you."}]}"#,
            "signed-out",
        ),
        (
            429,
            r#"{"errors":[{"code":88,"message":"Rate limit exceeded."}]}"#,
            "throttled",
        ),
        (
            404,
            r#"{"errors":[{"code":144,"message":"No status found with that ID."}]}"#,
            "missing",
        ),
        (
            403,
            r#"{"errors":[{"code":187,"message":"Status is a duplicate."}]}"#,
            "refused",
        ),
        (403, "<html>blocked</html>", "denied"),
        (503, "", "unreachable"),
    ];
    for (status, body, expected) in cases {
        let error = status_failure(status, body.as_bytes(), Some(Duration::from_secs(30)));
        let kind = match error {
            Error::SignedOut(_) => "signed-out",
            Error::Throttled(wait) => {
                assert_eq!(wait, Duration::from_secs(30));
                "throttled"
            }
            Error::Missing(_) => "missing",
            Error::Refused { code, .. } => {
                assert_eq!(code, 187);
                "refused"
            }
            Error::Denied(_) => "denied",
            Error::Unreachable(_) => "unreachable",
            other => panic!("unexpected {other:?}"),
        };
        assert_eq!(kind, expected, "{status} {body}");
    }
}

#[test]
fn graphql_errors_fail_only_without_data() {
    let partial = json!({ "data": { "home": {} }, "errors": [{ "message": "field", "code": 0 }] });
    assert_eq!(graphql_failure(&partial), None);
    let failed = json!({ "data": {}, "errors": [{ "message": "Authorization: Denied by access control", "extensions": { "code": 37 } }] });
    assert_eq!(
        graphql_failure(&failed),
        Some(Error::Denied("Denied by access control".to_owned()))
    );
}
