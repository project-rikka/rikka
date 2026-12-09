use rikka_mcp::protocol::{Revision, Tool};
use serde_json::json;

use crate::support::{Fixture, Raw, client, serve};

#[tokio::test(flavor = "multi_thread")]
async fn initialize_serves_legacy_client() {
    let (fixture, _) = Fixture::new();
    let mut raw = Raw::new(serve(fixture.clone()));

    let greeted = raw
        .ask(json!({
            "jsonrpc": "2.0", "id": 1, "method": "initialize",
            "params": {
                "protocolVersion": "2025-06-18",
                "capabilities": {},
                "clientInfo": { "name": "old", "version": "1" },
            },
        }))
        .await;
    assert_eq!(greeted["result"]["protocolVersion"], json!("2025-06-18"));
    assert_eq!(greeted["result"]["serverInfo"]["title"], json!("Fixture"));
    assert_eq!(
        greeted["result"]["capabilities"]["tools"]["listChanged"],
        json!(true)
    );
    assert!(greeted["result"].get("resultType").is_none());

    raw.send(json!({ "jsonrpc": "2.0", "method": "notifications/initialized" }))
        .await;
    let listed = raw
        .ask(json!({ "jsonrpc": "2.0", "id": 2, "method": "tools/list" }))
        .await;
    assert_eq!(listed["result"]["tools"][0]["name"], json!("say"));

    fixture.change();
    let changed = raw.next().await;
    assert_eq!(changed["method"], json!("notifications/tools/list_changed"));
}

#[tokio::test(flavor = "multi_thread")]
async fn negotiation_falls_back_to_initialize() {
    let (near, far) = tokio::io::duplex(1 << 16);
    let mut server = Raw::new(far);
    let (client, _notes) = client(near);

    let serving = tokio::spawn(async move {
        let probe = server.next().await;
        assert_eq!(probe["method"], json!("server/discover"));
        server
            .send(json!({
                "jsonrpc": "2.0", "id": probe["id"],
                "error": { "code": -32601, "message": "Method not found" },
            }))
            .await;
        let greeting = server.next().await;
        assert_eq!(greeting["method"], json!("initialize"));
        assert_eq!(greeting["params"]["protocolVersion"], json!("2025-11-25"));
        server
            .send(json!({
                "jsonrpc": "2.0", "id": greeting["id"],
                "result": {
                    "protocolVersion": "2025-03-26",
                    "capabilities": { "tools": {} },
                    "serverInfo": { "name": "old", "version": "1" },
                },
            }))
            .await;
        assert_eq!(
            server.next().await["method"],
            json!("notifications/initialized")
        );
        let listing = server.next().await;
        assert!(listing["params"].get("_meta").is_none(), "{listing}");
        server
            .send(json!({ "jsonrpc": "2.0", "id": listing["id"], "result": { "tools": [] } }))
            .await;
    });

    let greeting = client
        .negotiate(crate::support::PATIENCE)
        .await
        .expect("the legacy server should be greeted");
    assert_eq!(greeting.revision, Revision::V2025_03_26);
    let tools: Vec<Tool> = client.list_all().await.expect("tools should be listed");
    assert!(tools.is_empty());
    serving.await.expect("the fake server should finish");
}
