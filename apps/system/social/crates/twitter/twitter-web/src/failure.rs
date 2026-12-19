use std::time::Duration;

use serde_json::Value;
use twitter_core::Error;

use crate::json::{array, at, number, owned};

pub const CSRF_MISMATCH: u32 = 353;
pub const DUPLICATE_FAVORITE: u32 = 139;
pub const ALREADY_RETWEETED: u32 = 327;
pub const DUPLICATE_BOOKMARK: u32 = 405;

const SIGNED_OUT: [u32; 6] = [32, 89, 99, 215, 220, 239];
const THROTTLED: [u32; 3] = [88, 185, 344];
const MISSING: [u32; 7] = [8, 17, 34, 50, 63, 144, 385];
const DENIED: [u32; 7] = [37, 64, 136, 162, 179, 200, 326];

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ApiError {
    pub code: u32,
    pub message: String,
}

#[must_use]
pub fn api_errors(body: &Value) -> Vec<ApiError> {
    array(body, &["errors"])
        .iter()
        .map(|error| ApiError {
            code: number(error, &["code"])
                .or_else(|| number(error, &["extensions", "code"]))
                .unwrap_or(0) as u32,
            message: owned(error, &["message"])
                .map(|message| match message.split_once(": ") {
                    Some((_, rest)) if !rest.is_empty() => rest.to_owned(),
                    _ => message,
                })
                .unwrap_or_default(),
        })
        .collect()
}

#[must_use]
pub fn graphql_failure(body: &Value) -> Option<Error> {
    if at(body, &["data"]).is_some_and(|data| data.as_object().is_some_and(|map| !map.is_empty())) {
        return None;
    }
    let errors = api_errors(body);
    let first = errors.first()?;
    Some(from_code(first.code, &first.message, None))
}

#[must_use]
pub fn status_failure(status: u16, body: &[u8], retry_after: Option<Duration>) -> Error {
    let parsed: Value = serde_json::from_slice(body).unwrap_or(Value::Null);
    if let Some(first) = api_errors(&parsed).into_iter().next()
        && first.code != 0
    {
        return from_code(first.code, &first.message, retry_after);
    }
    let detail = String::from_utf8_lossy(body)
        .chars()
        .take(200)
        .collect::<String>();
    match status {
        401 => Error::SignedOut(detail),
        403 => Error::Denied(detail),
        404 => Error::Missing(detail),
        429 => Error::Throttled(retry_after.unwrap_or(Duration::from_secs(60))),
        _ => Error::Unreachable(format!("HTTP {status}: {detail}")),
    }
}

#[must_use]
pub fn from_code(code: u32, message: &str, retry_after: Option<Duration>) -> Error {
    if SIGNED_OUT.contains(&code) {
        Error::SignedOut(message.to_owned())
    } else if THROTTLED.contains(&code) {
        Error::Throttled(retry_after.unwrap_or(Duration::from_secs(60)))
    } else if MISSING.contains(&code) {
        Error::Missing(message.to_owned())
    } else if DENIED.contains(&code) {
        Error::Denied(message.to_owned())
    } else {
        Error::Refused {
            code,
            message: message.to_owned(),
        }
    }
}

#[must_use]
pub fn rate_limit_wait(
    reset_epoch_seconds: Option<u64>,
    now_epoch_seconds: u64,
) -> Option<Duration> {
    reset_epoch_seconds
        .map(|reset| Duration::from_secs(reset.saturating_sub(now_epoch_seconds).max(1)))
}
