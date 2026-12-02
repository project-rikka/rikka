use rikka_llm::wire::listing::{anthropic, codex};
use rikka_llm::wire::{ListedModel, Transport, endpoint, headers};
use rikka_llm::{Effort, Error, ServerTool, ThinkingOff};
use rikka_test_llm::{Exchange, Reply, Server};
use serde_json::{Value, json};

fn serving(answer: impl Fn(&Exchange) -> Value + Send + Sync + 'static) -> (Server, Transport) {
    let server = Server::routed(move |exchange| Reply::json(200, &answer(exchange)));
    let transport = Transport::new(
        endpoint(&format!("{}/v1/models", server.url())).expect("test server URL should parse"),
        headers().build().expect("no headers should build"),
    )
    .expect("test transport should build");
    (server, transport)
}

fn released(model: &ListedModel) -> Option<String> {
    model.released().map(|day| day.to_string())
}

#[tokio::test]
async fn anthropic_listing_follows_pages_and_reads_capabilities() {
    let (server, transport) = serving(|exchange| match exchange.path().contains("after_id=") {
        false => json!({
            "data": [{
                "id": "claude-sonnet-5-5",
                "display_name": "Claude Sonnet 5.5",
                "created_at": "2026-09-28T00:00:00Z",
                "lifecycle": "active",
                "max_input_tokens": 1_000_000,
                "max_tokens": 128_000,
                "capabilities": {
                    "image_input": { "supported": true },
                    "effort": {
                        "supported": true,
                        "low": { "supported": true },
                        "high": { "supported": true },
                        "max": { "supported": false }
                    },
                    "thinking": {
                        "supported": true,
                        "types": {
                            "adaptive": { "supported": true },
                            "between_tools": { "supported": true }
                        }
                    },
                    "server_tools": {
                        "supported": true,
                        "web_search": { "supported": true },
                        "code_execution": { "supported": true }
                    }
                }
            }],
            "has_more": true,
            "last_id": "claude-sonnet-5-5"
        }),
        true => json!({
            "data": [
                {
                    "id": "claude-sonnet-4-5-20250929",
                    "display_name": "Claude Sonnet 4.5",
                    "lifecycle": "deprecated",
                    "capabilities": null
                },
                { "id": "claude-2", "lifecycle": "retired" }
            ],
            "has_more": false,
            "last_id": "claude-2"
        }),
    });

    let listed = anthropic::models(&transport)
        .await
        .expect("listing should be read");

    let paths: Vec<String> = server
        .exchanges()
        .iter()
        .map(|exchange| exchange.path().to_owned())
        .collect();
    assert_eq!(
        paths,
        [
            "/v1/models?limit=1000",
            "/v1/models?limit=1000&after_id=claude-sonnet-5-5"
        ]
    );
    assert_eq!(listed.len(), 2);
    let current = &listed[0];
    assert_eq!(current.name(), Some("Claude Sonnet 5.5"));
    assert_eq!(
        (current.context(), current.output(), current.vision()),
        (Some(1_000_000), Some(128_000), Some(true))
    );
    assert_eq!(
        current.efforts(),
        Some([Effort::Off, Effort::Low, Effort::High].as_slice())
    );
    assert_eq!(current.thinking_off(), Some(ThinkingOff::BetweenTools));
    assert_eq!(
        current.server_tools(),
        Some([ServerTool::WebSearch, ServerTool::WebFetch].as_slice())
    );
    assert_eq!(released(current).as_deref(), Some("2026-09-28"));
    assert!(!current.is_deprecated());
    assert!(listed[1].is_deprecated());
    assert_eq!(listed[1].efforts(), None);
    assert_eq!(listed[1].server_tools(), None);
}

#[tokio::test]
async fn codex_listing_keeps_listed_models_in_priority_order() {
    let (_server, transport) = serving(|_| {
        json!({
            "models": [
                {
                    "slug": "gpt-5.5",
                    "display_name": "GPT-5.5",
                    "visibility": "list",
                    "priority": 13,
                    "context_window": 272_000,
                    "supported_reasoning_levels": [{ "effort": "low", "description": "" }],
                    "upgrade": { "model": "gpt-6.1-sol", "migration_markdown": "" }
                },
                {
                    "slug": "gpt-6.1-sol",
                    "display_name": "GPT-6.1-Sol",
                    "visibility": "list",
                    "priority": 1,
                    "context_window": 272_000,
                    "input_modalities": ["text", "image"],
                    "supported_reasoning_levels": [
                        { "effort": "xhigh", "description": "" },
                        { "effort": "low", "description": "" },
                        { "effort": "ultra", "description": "" }
                    ]
                },
                { "slug": "codex-auto-review", "visibility": "hide", "priority": 43 }
            ]
        })
    });

    let listed = codex::models(&transport)
        .await
        .expect("listing should be read");

    let ids: Vec<&str> = listed.iter().map(ListedModel::id).collect();
    assert_eq!(ids, ["gpt-6.1-sol", "gpt-5.5"]);
    assert_eq!(listed[0].name(), Some("GPT-6.1-Sol"));
    assert_eq!(listed[0].context(), Some(272_000));
    assert_eq!(listed[0].vision(), Some(true));
    assert_eq!(
        listed[0].efforts(),
        Some([Effort::Low, Effort::XHigh].as_slice())
    );
    assert!(listed[1].is_deprecated());
}

#[tokio::test]
async fn listing_without_its_models_is_malformed() {
    let (_server, transport) = serving(|_| json!({ "object": "list" }));

    for listed in [
        anthropic::models(&transport).await,
        codex::models(&transport).await,
    ] {
        assert!(matches!(listed, Err(Error::Malformed(_))), "{listed:?}");
    }
}
