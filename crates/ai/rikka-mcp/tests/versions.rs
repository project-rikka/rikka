use serde_json::json;

use crate::support::{Fixture, Raw, modern_meta, serve};

#[tokio::test(flavor = "multi_thread")]
async fn requests_without_version_are_refused() {
    let (fixture, _) = Fixture::new();
    let mut raw = Raw::new(serve(fixture));

    let unknown = raw
        .ask(json!({
            "jsonrpc": "2.0", "id": 1, "method": "tools/list",
            "params": { "_meta": {
                "io.modelcontextprotocol/protocolVersion": "2099-01-01",
                "io.modelcontextprotocol/clientCapabilities": {},
            } },
        }))
        .await;
    assert_eq!(unknown["error"]["code"], json!(-32022));
    assert_eq!(
        unknown["error"]["data"]["supported"][0],
        json!("2026-07-28")
    );
    assert_eq!(unknown["error"]["data"]["requested"], json!("2099-01-01"));

    let bare = raw
        .ask(json!({ "jsonrpc": "2.0", "id": 2, "method": "tools/list" }))
        .await;
    assert_eq!(bare["error"]["code"], json!(-32602));

    let incapable = raw
        .ask(json!({
            "jsonrpc": "2.0", "id": 3, "method": "tools/list",
            "params": { "_meta": { "io.modelcontextprotocol/protocolVersion": "2026-07-28" } },
        }))
        .await;
    assert_eq!(incapable["error"]["code"], json!(-32602));

    let unheard = raw
        .ask(json!({
            "jsonrpc": "2.0", "id": 4, "method": "resources/list",
            "params": { "_meta": modern_meta() },
        }))
        .await;
    assert_eq!(unheard["error"]["code"], json!(-32601));

    let garbled = raw.ask(json!("not a message")).await;
    assert_eq!(garbled["error"]["code"], json!(-32600));
    assert!(garbled["id"].is_null());
}

#[tokio::test(flavor = "multi_thread")]
async fn modern_results_carry_type_cache_and_identity() {
    let (fixture, _) = Fixture::new();
    let mut raw = Raw::new(serve(fixture));

    let discovered = raw
        .ask(json!({
            "jsonrpc": "2.0", "id": "d", "method": "server/discover",
            "params": { "_meta": modern_meta() },
        }))
        .await;
    let result = &discovered["result"];
    assert_eq!(result["resultType"], json!("complete"));
    assert_eq!(result["supportedVersions"][0], json!("2026-07-28"));
    assert!(result["ttlMs"].is_u64());
    assert_eq!(result["cacheScope"], json!("public"));
    assert_eq!(
        result["_meta"]["io.modelcontextprotocol/serverInfo"]["name"],
        json!("fixture")
    );

    let listed = raw
        .ask(json!({
            "jsonrpc": "2.0", "id": "l", "method": "tools/list",
            "params": { "_meta": modern_meta() },
        }))
        .await;
    assert_eq!(listed["result"]["ttlMs"], json!(0));
}
