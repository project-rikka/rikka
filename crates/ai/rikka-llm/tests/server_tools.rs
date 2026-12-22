use rikka_llm::wire::{Messages, Transport, endpoint, headers, lineup, listing};
use rikka_llm::{
    Cache, Content, Event, Hosted, HostedOutcome, HostedPart, HostedTool, Message, Model,
    ModelInfo, Response, ServerTool, Stop, Tool, ToolResult,
};
use rikka_test_llm::{Exchange, Reply, Server};
use serde_json::{Value, json};

use crate::support::{events, finished, sent};

fn transport(server: &Server) -> Transport {
    Transport::new(
        endpoint(server.url()).expect("test server URL should parse"),
        headers().build().expect("headers should build"),
    )
    .expect("transport should build")
}

fn listed(tools: &[ServerTool]) -> ModelInfo {
    ModelInfo::new("claude-opus-5-5", "Claude Opus 5.5", 1_000_000, 128_000)
        .with_server_tools(tools.to_vec())
        .with_programmatic_tools(true)
}

fn serving(server: &Server, model: &ModelInfo) -> Model {
    Messages::new(transport(server), model.id())
        .listed(model)
        .build()
}

fn hosting(server: &Server, tools: &[ServerTool]) -> Model {
    serving(server, &listed(tools))
}

async fn answering(content: Value, stop: &str) -> Response {
    let body = json!({
        "id": "msg_3",
        "model": "claude-opus-5-5",
        "content": content,
        "stop_reason": stop,
        "usage": {},
    });
    let server = Server::routed(move |_: &Exchange| Reply::json(200, &body));
    hosting(&server, &ServerTool::ALL)
        .chat()
        .user("what is new in rust?")
        .send()
        .await
        .expect("answer should decode")
}

#[tokio::test]
async fn server_tools_are_declared_only_where_model_hosts_them() {
    let cases = [
        (
            listed(&ServerTool::ALL),
            None,
            json!([
                { "type": "web_search_20260318", "name": "web_search" },
                {
                    "type": "web_fetch_20260318",
                    "name": "web_fetch",
                    "max_content_tokens": 50_000,
                    "cache_control": { "type": "ephemeral" },
                },
            ]),
        ),
        (
            listed(&[ServerTool::WebFetch]).with_programmatic_tools(false),
            None,
            json!([{
                "type": "web_fetch_20260318",
                "name": "web_fetch",
                "max_content_tokens": 25_000,
                "allowed_callers": ["direct"],
                "cache_control": { "type": "ephemeral" },
            }]),
        ),
        (listed(&[]), None, Value::Null),
        (
            listed(&ServerTool::ALL),
            Some("claude-haiku-5-5"),
            Value::Null,
        ),
    ];

    for (listed, model_override, declared) in cases {
        let server = Server::streaming(&[]);
        let model = serving(&server, &listed);
        let mut chat = model
            .chat()
            .cache(Cache::Conversation)
            .server_tools(ServerTool::ALL)
            .user("what changed in rust this year?");
        if let Some(name) = model_override {
            chat = chat.model(name);
        }
        let body = sent(&model, &chat.build(), &server).await;

        assert_eq!(body["tools"], declared, "{listed:?} {model_override:?}");
    }
}

#[tokio::test]
async fn listing_tells_which_models_call_web_tools_from_code() {
    let model = |id: &str, programmatic: bool| {
        json!({
            "id": id,
            "max_input_tokens": 200_000,
            "capabilities": {
                "code_execution": { "supported": programmatic },
                "server_tools": {
                    "web_search": { "supported": true },
                    "code_execution": { "supported": true },
                },
            },
        })
    };
    let page =
        json!({ "data": [model("claude-opus-5-6", true), model("claude-haiku-4-5", false)] });
    let server = Server::routed(move |_: &Exchange| Reply::json(200, &page));

    let models = lineup(
        listing::anthropic::models(&transport(&server))
            .await
            .expect("listing should decode"),
    );

    let programmatic: Vec<(&str, bool)> = models
        .iter()
        .map(|model| (model.id(), model.programmatic_tools()))
        .collect();
    assert_eq!(
        programmatic,
        [("claude-opus-5-6", true), ("claude-haiku-4-5", false)]
    );
    assert!(
        models
            .iter()
            .all(|model| model.server_tools() == ServerTool::ALL)
    );
}

fn code_call() -> Value {
    json!({
        "type": "server_tool_use",
        "id": "srvtoolu_code",
        "name": "code_execution",
        "input": { "code": "print(await web_fetch({'url': 'https://rust-lang.org/'}))" },
    })
}

fn nested_fetch() -> [Value; 2] {
    let caller = json!({ "type": "code_execution_20260120", "tool_id": "srvtoolu_code" });
    [
        json!({
            "type": "server_tool_use",
            "id": "srvtoolu_fetch",
            "name": "web_fetch",
            "input": { "url": "https://rust-lang.org/" },
            "caller": caller,
        }),
        json!({
            "type": "web_fetch_tool_result",
            "tool_use_id": "srvtoolu_fetch",
            "content": {
                "type": "web_fetch_result",
                "url": "https://rust-lang.org/",
                "content": { "type": "document", "title": "Rust" },
            },
            "caller": caller,
        }),
    ]
}

fn code_result() -> Value {
    json!({
        "type": "code_execution_tool_result",
        "tool_use_id": "srvtoolu_code",
        "content": {
            "type": "encrypted_code_execution_result",
            "encrypted_stdout": "EqgfCioIARgB",
            "stderr": "",
            "return_code": 0,
            "content": [],
        },
    })
}

#[tokio::test]
async fn page_fetched_from_code_replays_verbatim_in_its_container() {
    let [fetch, page] = nested_fetch();
    let code = code_call();
    let result = code_result();
    let mut opened_code = code.clone();
    opened_code["input"] = json!({});
    let frames = [
        json!({ "type": "message_start", "message": { "id": "msg_1", "model": "claude-opus-5-5", "usage": { "input_tokens": 1_000 } } }),
        json!({ "type": "content_block_start", "index": 0, "content_block": opened_code }),
        json!({ "type": "content_block_delta", "index": 0, "delta": { "type": "input_json_delta", "partial_json": code["input"].to_string() } }),
        json!({ "type": "content_block_stop", "index": 0 }),
        json!({ "type": "content_block_start", "index": 1, "content_block": fetch }),
        json!({ "type": "content_block_stop", "index": 1 }),
        json!({ "type": "content_block_start", "index": 2, "content_block": page }),
        json!({ "type": "content_block_stop", "index": 2 }),
        json!({ "type": "content_block_start", "index": 3, "content_block": result }),
        json!({ "type": "content_block_stop", "index": 3 }),
        json!({
            "type": "message_delta",
            "delta": {
                "stop_reason": "pause_turn",
                "container": { "id": "container_1", "expires_at": "2020-01-01T00:00:00Z" },
            },
            "usage": {
                "input_tokens": 3_000,
                "output_tokens": 90,
                "iterations": [
                    { "type": "message", "input_tokens": 1_000, "output_tokens": 50 },
                    { "type": "message", "input_tokens": 2_000, "output_tokens": 40 },
                    { "type": "compaction", "input_tokens": 9_000, "output_tokens": 9 },
                ],
            },
        }),
        json!({ "type": "message_stop" }),
    ]
    .map(|frame| frame.to_string());
    let server = Server::streaming(&frames.iter().map(String::as_str).collect::<Vec<_>>());
    let model = hosting(&server, &ServerTool::ALL);
    let asked = model
        .chat()
        .server_tools(ServerTool::ALL)
        .user("what is new in rust?");
    let events = events(&model, &asked.clone().build()).await;

    assert_eq!(
        server.exchanges()[0].header("anthropic-beta"),
        Some("compact-2026-01-12"),
        "the API reports each sampling only under this flag"
    );
    let parts: Vec<(HostedTool, Option<&str>)> = events
        .iter()
        .filter_map(|event| match event {
            Event::Hosted(part) => Some((part.tool(), part.caller())),
            _ => None,
        })
        .collect();
    assert_eq!(
        parts,
        [
            (HostedTool::CodeExecution, None),
            (HostedTool::WebFetch, Some("srvtoolu_code")),
            (HostedTool::WebFetch, Some("srvtoolu_code")),
            (HostedTool::CodeExecution, None),
        ]
    );
    let response = finished(&events).clone();
    assert_eq!(response.usage().total(), 3_090);
    assert_eq!(response.context_tokens(), 2_040);

    let paused = asked.message(response.into_message());
    for (request, container) in [
        (paused.clone(), json!("container_1")),
        (paused.user("thanks"), Value::Null),
    ] {
        let next = Server::streaming(&[]);
        let model = hosting(&next, &ServerTool::ALL);
        let body = sent(&model, &request.build(), &next).await;
        assert_eq!(
            body["messages"][1]["content"],
            json!([code, fetch, page, result])
        );
        assert_eq!(body["container"], container);
    }
}

#[tokio::test]
async fn interrupted_code_takes_its_nested_calls_with_it() {
    let [fetch, page] = nested_fetch();
    let cut = answering(json!([code_call(), fetch, page]), "pause_turn")
        .await
        .into_message();
    let resumed = answering(
        json!([code_result(), { "type": "text", "text": "Done." }]),
        "end_turn",
    )
    .await
    .into_message();

    let cases = [
        ("nothing", vec![], Some(3)),
        (
            "the rest of the answer",
            vec![resumed, Message::user("thanks")],
            Some(3),
        ),
        ("a new question", vec![Message::user("never mind")], None),
    ];
    for (follow, messages, blocks) in cases {
        let server = Server::streaming(&[]);
        let model = hosting(&server, &ServerTool::ALL);
        let request = model
            .chat()
            .server_tools(ServerTool::ALL)
            .user("what is new in rust?")
            .message(cut.clone())
            .messages(messages)
            .build();
        let body = sent(&model, &request, &server).await;

        let replayed = &body["messages"][1];
        let kept = (replayed["role"] == "assistant")
            .then(|| replayed["content"].as_array().map(Vec::len))
            .flatten();
        assert_eq!(kept, blocks, "{follow}");
    }
}

#[tokio::test]
async fn web_search_blocks_stream_and_replay_verbatim() {
    let result = json!({
        "type": "web_search_tool_result",
        "tool_use_id": "srvtoolu_1",
        "content": [{
            "type": "web_search_result",
            "url": "https://blog.rust-lang.org/",
            "title": "Rust Blog",
            "encrypted_content": "EqgfCioIARgB",
            "page_age": "May 1, 2026",
        }],
    });
    let frames = [
        json!({ "type": "message_start", "message": { "id": "msg_1", "model": "claude-opus-5-5", "usage": {} } }),
        json!({ "type": "content_block_start", "index": 0, "content_block": { "type": "text", "text": "" } }),
        json!({ "type": "content_block_delta", "index": 0, "delta": { "type": "text_delta", "text": "Let me look." } }),
        json!({ "type": "content_block_stop", "index": 0 }),
        json!({ "type": "content_block_start", "index": 1, "content_block": { "type": "server_tool_use", "id": "srvtoolu_1", "name": "web_search", "input": {} } }),
        json!({ "type": "content_block_delta", "index": 1, "delta": { "type": "input_json_delta", "partial_json": "{\"query\":" } }),
        json!({ "type": "content_block_delta", "index": 1, "delta": { "type": "input_json_delta", "partial_json": "\"rust 2026\"}" } }),
        json!({ "type": "content_block_stop", "index": 1 }),
        json!({ "type": "content_block_start", "index": 2, "content_block": result }),
        json!({ "type": "content_block_stop", "index": 2 }),
        json!({ "type": "content_block_start", "index": 3, "content_block": { "type": "text", "text": "" } }),
        json!({ "type": "content_block_delta", "index": 3, "delta": { "type": "text_delta", "text": "Found it." } }),
        json!({ "type": "content_block_stop", "index": 3 }),
        json!({ "type": "message_delta", "delta": { "stop_reason": "pause_turn" }, "usage": { "output_tokens": 9 } }),
        json!({ "type": "message_stop" }),
    ]
    .map(|frame| frame.to_string());
    let server = Server::streaming(&frames.iter().map(String::as_str).collect::<Vec<_>>());
    let model = hosting(&server, &ServerTool::ALL);
    let request = model
        .chat()
        .server_tools(ServerTool::ALL)
        .user("what changed in rust this year?")
        .build();

    let events = events(&model, &request).await;
    let parts: Vec<&HostedPart> = events
        .iter()
        .filter_map(|event| match event {
            Event::Hosted(part) => Some(part),
            _ => None,
        })
        .collect();
    assert_eq!(
        parts[0],
        &HostedPart::Call {
            id: "srvtoolu_1".to_owned(),
            tool: HostedTool::WebSearch,
            input: json!({ "query": "rust 2026" }),
            caller: None,
        }
    );
    let HostedPart::Result {
        id,
        tool: HostedTool::WebSearch,
        outcome: HostedOutcome::Found(found),
        ..
    } = parts[1]
    else {
        panic!("search should answer with results: {:?}", parts[1]);
    };
    assert_eq!(id, "srvtoolu_1");
    assert_eq!(found[0].url(), "https://blog.rust-lang.org/");
    assert_eq!(found[0].title(), Some("Rust Blog"));
    assert_eq!(found[0].date(), Some("May 1, 2026"));

    let response = finished(&events).clone();
    assert_eq!(response.stop(), &Stop::Paused);
    let hosted: Vec<&Hosted> = response
        .content()
        .iter()
        .filter_map(Content::as_hosted)
        .collect();
    assert_eq!(hosted.len(), 2);
    let stored = serde_json::to_value(hosted[1]).expect("hosted block should serialize");
    let restored: Hosted = serde_json::from_value(stored).expect("hosted block should restore");
    assert_eq!(&restored, hosted[1]);

    let next = Server::streaming(&[]);
    let model = hosting(&next, &ServerTool::ALL);
    let continued = model
        .chat()
        .cache(Cache::Conversation)
        .server_tools(ServerTool::ALL)
        .user("what changed in rust this year?")
        .message(response.into_message())
        .build();
    let body = sent(&model, &continued, &next).await;

    let replayed = &body["messages"][1]["content"];
    assert_eq!(
        replayed[1],
        json!({
            "type": "server_tool_use",
            "id": "srvtoolu_1",
            "name": "web_search",
            "input": { "query": "rust 2026" },
        })
    );
    assert_eq!(replayed[2], result);
    assert!(replayed[3].get("cache_control").is_some());
}

#[tokio::test]
async fn unanswered_server_call_is_dropped_before_new_turn() {
    let response = answering(
        json!([
            { "type": "text", "text": "Searching." },
            { "type": "server_tool_use", "id": "srvtoolu_3", "name": "web_search", "input": { "query": "rust" } },
        ]),
        "pause_turn",
    )
    .await;
    assert_eq!(response.stop(), &Stop::Paused);

    for (follow, blocks) in [(None, 2), (Some("never mind"), 1)] {
        let server = Server::streaming(&[]);
        let model = hosting(&server, &ServerTool::ALL);
        let mut chat = model
            .chat()
            .server_tools(ServerTool::ALL)
            .user("what is new in rust?")
            .message(response.message());
        if let Some(follow) = follow {
            chat = chat.user(follow);
        }
        let body = sent(&model, &chat.build(), &server).await;

        let replayed = body["messages"][1]["content"]
            .as_array()
            .expect("assistant turn should hold blocks");
        assert_eq!(replayed.len(), blocks, "{follow:?}");
        assert_eq!(replayed[0]["text"], json!("Searching."));
    }
}

#[tokio::test]
async fn server_call_beside_client_call_waits_only_for_bare_results() {
    let tool = |name: &str| {
        Tool::new(name)
            .description("Does it")
            .string("what", "What to act on")
            .build()
            .expect("tool should be valid")
    };
    let asked = answering(
        json!([
            { "type": "server_tool_use", "id": "srvtoolu_4", "name": "web_fetch", "input": { "url": "https://rust-lang.org/" } },
            { "type": "tool_use", "id": "toolu_1", "name": "load", "input": { "what": "weather" } },
        ]),
        "tool_use",
    )
    .await
    .into_message();
    assert!(asked.awaits_server_tools());
    let fetched = answering(
        json!([
            {
                "type": "web_fetch_tool_result",
                "tool_use_id": "srvtoolu_4",
                "content": { "type": "web_fetch_tool_result_error", "error_code": "unavailable" },
            },
            { "type": "text", "text": "It is down." },
        ]),
        "end_turn",
    )
    .await
    .into_message();

    let result = || ToolResult::new("toolu_1", "loaded");
    let results = || Message::tool_results([result()]);
    let cases = [
        ("results alone", vec![results()], true),
        (
            "a notice beside the results",
            vec![results().with(Content::text("a job ended"))],
            false,
        ),
        (
            "output pushed out by a loaded tool",
            vec![Message::tool_results([result().reference("weather")])],
            false,
        ),
        (
            "a message after the results",
            vec![results(), Message::user("continue")],
            false,
        ),
        (
            "a result in the next answer",
            vec![results(), fetched, Message::user("thanks")],
            true,
        ),
    ];
    for (follow, messages, kept) in cases {
        let server = Server::streaming(&[]);
        let model = hosting(&server, &ServerTool::ALL);
        let chat = model
            .chat()
            .server_tools(ServerTool::ALL)
            .tool(tool("load"))
            .tool(tool("weather").deferred())
            .user("what is new in rust?")
            .message(asked.clone());
        let request = messages
            .into_iter()
            .fold(chat, |chat, message| chat.message(message))
            .build();
        let body = sent(&model, &request, &server).await;

        let replayed: Vec<&Value> = body["messages"][1]["content"]
            .as_array()
            .expect("assistant turn should hold blocks")
            .iter()
            .map(|block| &block["type"])
            .collect();
        let expected: &[&str] = match kept {
            true => &["server_tool_use", "tool_use"],
            false => &["tool_use"],
        };
        assert_eq!(replayed, expected, "{follow}");
    }
}
