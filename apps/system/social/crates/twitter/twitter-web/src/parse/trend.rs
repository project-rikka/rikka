use serde_json::Value;
use twitter_core::Trend;

use crate::json::{array, number, owned};

pub(crate) fn trend(content: &Value) -> Option<Trend> {
    let name = owned(content, &["name"])?;
    let query = owned(content, &["url", "url"])
        .and_then(|url| query_of(&url))
        .or_else(|| {
            array(content, &["url", "urt_endpoint_options", "request_params"])
                .iter()
                .find(|param| owned(param, &["key"]).as_deref() == Some("query"))
                .and_then(|param| owned(param, &["value"]))
        })
        .unwrap_or_else(|| name.clone());
    Some(Trend {
        query,
        rank: number(content, &["rank"]).and_then(|rank| u32::try_from(rank).ok()),
        context: owned(content, &["trend_metadata", "domain_context"]),
        volume: owned(content, &["trend_metadata", "meta_description"]),
        name,
    })
}

fn query_of(url: &str) -> Option<String> {
    let (_, query) = url.split_once('?')?;
    query.split('&').find_map(|pair| {
        let value = pair
            .strip_prefix("q=")
            .or_else(|| pair.strip_prefix("query="))?;
        percent_encoding::percent_decode_str(&value.replace('+', " "))
            .decode_utf8()
            .ok()
            .map(|decoded| decoded.into_owned())
    })
}
