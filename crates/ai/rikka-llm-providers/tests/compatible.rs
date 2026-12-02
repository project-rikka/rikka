use rikka_llm::{Error, Model, Response, Stop};
use rikka_llm_providers::{Endpoint, EndpointCredentials, Header, Wire};
use rikka_test_llm::{Exchange, Reply, Server};
use serde_json::{Value, json};

const KEY: &str = "notarealkey";
const MODEL: &str = "qwen3:8b";
const CHAT: &str = "/v1/chat/completions";
fn endpoint(server: &Server, wire: Wire) -> Endpoint {
    Endpoint::new(server.url())
        .expect("the server's address should be an endpoint")
        .with_wire(wire)
}

fn credentials() -> EndpointCredentials {
    let header = Header::new("x-gateway-team", "rikka").expect("header should be valid");
    EndpointCredentials::new(KEY, vec![header])
}

fn connected(server: &Server, wire: Wire) -> Model {
    endpoint(server, wire)
        .connect(&credentials(), MODEL)
        .expect("model should connect")
}

fn streaming(frames: &[&str]) -> Server {
    let reply = Reply::events(frames);
    Server::routed(move |exchange: &Exchange| match exchange.path() {
        CHAT => reply.clone(),
        _ => Reply::json(404, &json!({ "error": "not found" })),
    })
}

async fn answer(model: &Model) -> rikka_llm::Result<Response> {
    model
        .chat()
        .user("hi")
        .max_tokens(256)
        .stream()
        .await?
        .response()
        .await
}

fn asked(server: &Server, path: &str) -> Exchange {
    server
        .exchanges()
        .into_iter()
        .find(|exchange| exchange.path() == path)
        .unwrap_or_else(|| panic!("nothing asked {path}"))
}

#[tokio::test]
async fn streamed_answer_reaches_the_endpoint() {
    let server = streaming(&[
        r#"{"id":"chatcmpl-1","model":"qwen3:8b","choices":[{"index":0,"delta":{"role":"assistant","content":"Hel"}}]}"#,
        r#"{"id":"chatcmpl-1","choices":[{"index":0,"delta":{"content":"lo"},"finish_reason":"stop"}]}"#,
        r#"{"id":"chatcmpl-1","choices":[],"usage":{"prompt_tokens":30,"completion_tokens":5}}"#,
        "[DONE]",
    ]);
    let response = answer(&connected(&server, Wire::Completions))
        .await
        .expect("answer should stream");

    assert_eq!(response.text(), "Hello");
    assert_eq!(response.stop(), &Stop::End);
    assert_eq!(response.usage().output, 5);
    let asked = asked(&server, CHAT);
    assert_eq!(asked.method(), "POST");
    assert_eq!(asked.header("authorization"), Some("Bearer notarealkey"));
    assert_eq!(asked.header("x-gateway-team"), Some("rikka"));
    let body = asked.body().expect("a body should be sent");
    assert_eq!(body["model"], json!(MODEL));
    assert_eq!(body["max_tokens"], json!(256));
    for absent in ["max_completion_tokens", "prompt_cache_key"] {
        assert!(body.get(absent).is_none(), "{absent} was sent");
    }
}

#[tokio::test]
async fn tool_call_deltas_assemble() {
    let cases: [(&str, &[&str]); 4] = [
        (
            "split arguments",
            &[
                r#"{"choices":[{"delta":{"tool_calls":[{"index":0,"id":"call_a","type":"function","function":{"name":"read","arguments":""}}]}}]}"#,
                r#"{"choices":[{"delta":{"tool_calls":[{"index":0,"function":{"arguments":"{\"path\":"}}]}}]}"#,
                r#"{"choices":[{"delta":{"tool_calls":[{"index":0,"function":{"arguments":"\"a.txt\"}"}}]}}]}"#,
                r#"{"choices":[{"delta":{"tool_calls":[{"index":1,"id":"call_b","function":{"name":"list","arguments":"{\"path\":\"b\"}"}}]},"finish_reason":"tool_calls"}]}"#,
                "[DONE]",
            ],
        ),
        (
            "whole calls stopped as an ordinary answer",
            &[
                r#"{"choices":[{"delta":{"tool_calls":[{"index":0,"id":"call_a","function":{"name":"read","arguments":"{\"path\":\"a.txt\"}"}},{"index":1,"id":"call_b","function":{"name":"list","arguments":"{\"path\":\"b\"}"}}]}}]}"#,
                r#"{"choices":[{"delta":{},"finish_reason":"stop"}]}"#,
                "[DONE]",
            ],
        ),
        (
            "unnumbered calls without ids",
            &[
                r#"{"choices":[{"delta":{"tool_calls":[{"function":{"name":"read","arguments":"{\"path\":\"a.txt\"}"}}]}}]}"#,
                r#"{"choices":[{"delta":{"tool_calls":[{"function":{"name":"list","arguments":"{\"path\":\"b\"}"}}]},"finish_reason":"tool_calls"}]}"#,
                "[DONE]",
            ],
        ),
        (
            "arguments as objects under one index",
            &[
                r#"{"choices":[{"delta":{"tool_calls":[{"index":0,"id":"call_a","function":{"name":"read","arguments":{"path":"a.txt"}}}]}}]}"#,
                r#"{"choices":[{"delta":{"tool_calls":[{"index":0,"id":"call_b","function":{"name":"list","arguments":{"path":"b"}}}]},"finish_reason":"tool_calls"}]}"#,
                "[DONE]",
            ],
        ),
    ];

    for (case, frames) in cases {
        let server = streaming(frames);
        let response = answer(&connected(&server, Wire::Completions))
            .await
            .unwrap_or_else(|error| panic!("{case}: {error}"));

        assert_eq!(response.stop(), &Stop::ToolUse, "{case}");
        let calls: Vec<(&str, &Value)> = response
            .tool_calls()
            .map(|call| (call.name(), call.input()))
            .collect();
        assert_eq!(
            calls,
            [
                ("read", &json!({ "path": "a.txt" })),
                ("list", &json!({ "path": "b" }))
            ],
            "{case}"
        );
        let ids: Vec<&str> = response.tool_calls().map(|call| call.id()).collect();
        assert!(
            ids.iter().all(|id| !id.is_empty()) && ids[0] != ids[1],
            "{case}: {ids:?}"
        );
    }
}

#[tokio::test]
async fn refusals_are_read_from_each_shape() {
    let cases = [
        (
            400,
            json!({ "object": "error", "message": "This model's maximum context length is 4096 tokens. However, you requested 9000 tokens.", "type": "BadRequestError", "code": 400 }),
            "context overflow",
        ),
        (
            400,
            json!({ "error": { "code": 400, "message": "the request exceeds the available context size, try increasing it", "type": "exceed_context_size_error" } }),
            "context overflow",
        ),
        (
            404,
            json!({ "error": { "message": "model \"qwen3:8b\" not found, try pulling it first", "type": "api_error" } }),
            "unknown model",
        ),
        (
            400,
            json!({ "error": "Invalid model identifier" }),
            "rejected: Invalid model identifier",
        ),
        (
            401,
            json!({ "error": { "message": "invalid key", "code": "invalid_api_key" } }),
            "unauthorized",
        ),
    ];

    for (status, body, expected) in cases {
        let refusal = body.clone();
        let server = Server::routed(move |_: &Exchange| Reply::json(status, &refusal));
        let error = answer(&connected(&server, Wire::Completions))
            .await
            .expect_err("the server refused");
        let read = match &error {
            Error::ContextOverflow => "context overflow".to_owned(),
            Error::UnknownModel(_) => "unknown model".to_owned(),
            Error::Unauthorized => "unauthorized".to_owned(),
            Error::Rejected(reason) => format!("rejected: {reason}"),
            other => format!("{other:?}"),
        };
        assert_eq!(read, expected, "{body}");
    }
}

#[tokio::test]
async fn streamed_error_ends_the_answer() {
    for frame in [
        r#"{"error":{"message":"the backend crashed"}}"#,
        r#"{"error":"the backend crashed"}"#,
        r#"{"object":"error","message":"the backend crashed","type":"InternalServerError","code":500}"#,
    ] {
        let server = streaming(&[r#"{"choices":[{"delta":{"content":"partial"}}]}"#, frame]);
        let error = answer(&connected(&server, Wire::Completions))
            .await
            .expect_err("the stream failed");

        assert!(
            matches!(&error, Error::Rejected(reason) if reason == "the backend crashed"),
            "{frame}: {error:?}"
        );
    }
}
