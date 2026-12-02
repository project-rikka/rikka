use rikka_llm::wire::ResponsesDialect;
use rikka_llm::{Content, Effort, Event, Message, Reveal, Stop, ToolResult, ToolUse, Vendor};
use serde_json::json;

use rikka_test_llm::Server;

use crate::support::{answer, events, finished, sent};

#[tokio::test]
async fn requests_disable_server_storage() {
    let server = Server::streaming(&[]);
    let model = server.responses("gpt-5.2", ResponsesDialect::OpenAi);
    let request = model
        .chat()
        .system("be brief")
        .effort(Effort::XHigh)
        .reveal(Reveal::Summary)
        .user("hello")
        .assistant(vec![
            Content::text("checking"),
            Content::ToolUse(ToolUse::new(
                "call_1",
                "get_weather",
                json!({ "location": "Tokyo" }),
            )),
        ])
        .message(Message::tool_results([ToolResult::new("call_1", "28C")]))
        .build();
    let body = sent(&model, &request, &server).await;

    assert_eq!(body["store"], json!(false));
    assert_eq!(body["include"], json!(["reasoning.encrypted_content"]));
    assert_eq!(body["instructions"], json!("be brief"));
    assert_eq!(
        body["reasoning"],
        json!({ "effort": "xhigh", "summary": "auto" })
    );
    let input = &body["input"];
    assert_eq!(
        input[0],
        json!({
            "type": "message",
            "role": "user",
            "content": [{ "type": "input_text", "text": "hello" }],
        })
    );
    assert_eq!(input[1]["role"], json!("assistant"));
    assert_eq!(input[1]["content"][0]["type"], json!("output_text"));
    assert_eq!(input[2]["type"], json!("function_call"));
    assert_eq!(input[2]["call_id"], json!("call_1"));
    assert_eq!(input[2]["arguments"], json!(r#"{"location":"Tokyo"}"#));
    assert_eq!(input[3]["type"], json!("function_call_output"));
    assert_eq!(input[3]["call_id"], json!("call_1"));
}

#[tokio::test]
async fn response_is_built_from_completed_object() {
    let server = Server::streaming(&[
        r#"{"type":"response.created","response":{"id":"resp_1","model":"gpt-5.2"}}"#,
        r#"{"type":"response.output_text.delta","delta":"Hel"}"#,
        r#"{"type":"response.output_text.delta","delta":"lo"}"#,
        r#"{"type":"response.completed","response":{"id":"resp_1","model":"gpt-5.2","status":"completed","output":[{"type":"message","role":"assistant","content":[{"type":"output_text","text":"Hello"}]}],"usage":{"input_tokens":30,"input_tokens_details":{"cached_tokens":10,"cache_write_tokens":0},"output_tokens":5,"output_tokens_details":{"reasoning_tokens":2}}}}"#,
    ]);
    let model = server.responses("gpt-5.2", ResponsesDialect::Codex);
    let events = events(&model, &model.chat().user("hi").build()).await;

    assert_eq!(
        events.first(),
        Some(&Event::Start {
            id: "resp_1".to_owned(),
            model: "gpt-5.2".to_owned(),
        })
    );
    let response = finished(&events);
    assert_eq!(response.text(), "Hello");
    assert_eq!(response.stop(), &Stop::End);
    assert_eq!(response.usage().input, 20);
    assert_eq!(response.usage().cache_read, 10);
    assert_eq!(response.usage().reasoning, 2);
}

#[tokio::test]
async fn usage_only_close_uses_streamed_items() {
    let server = Server::streaming(&[
        r#"{"type":"response.created","response":{"id":"resp_5","model":"gpt-5.2-codex"}}"#,
        r#"{"type":"response.output_item.done","item":{"type":"reasoning","id":"rs_1","summary":[],"encrypted_content":"gAAA"},"output_index":0}"#,
        r#"{"type":"response.output_item.added","item":{"type":"function_call","call_id":"call_1","name":"read"},"output_index":1}"#,
        r#"{"type":"response.function_call_arguments.delta","delta":"{\"path\":","output_index":1}"#,
        r#"{"type":"response.function_call_arguments.delta","delta":" \"a\"}","output_index":1}"#,
        r#"{"type":"response.output_item.done","item":{"type":"function_call","call_id":"call_1","name":"read","arguments":"{\"path\": \"a\"}"},"output_index":1}"#,
        r#"{"type":"response.completed","response":{"id":"resp_5","usage":{"input_tokens":9,"output_tokens":4}}}"#,
    ]);
    let model = server.responses("gpt-5.2-codex", ResponsesDialect::Codex);
    let events = events(&model, &model.chat().user("hi").build()).await;

    assert!(events.contains(&Event::ToolStart {
        index: 0,
        id: "call_1".to_owned(),
        name: "read".to_owned(),
    }));
    let response = finished(&events);
    assert_eq!(response.model(), "gpt-5.2-codex");
    assert_eq!(response.stop(), &Stop::ToolUse);
    assert_eq!(
        response
            .tool_calls()
            .next()
            .map(|call| call.input().clone()),
        Some(json!({ "path": "a" }))
    );
    assert!(
        response
            .reasoning()
            .next()
            .expect("reasoning should be kept")
            .is_replayable(Vendor::OpenAi)
    );
    assert_eq!(response.usage().input, 9);
}

#[tokio::test]
async fn truncation_and_refusal_are_reported() {
    for (frame, stop) in [
        (
            r#"{"type":"response.incomplete","response":{"id":"resp_3","model":"gpt-5.2","status":"incomplete","incomplete_details":{"reason":"max_output_tokens"},"output":[{"type":"message","role":"assistant","content":[{"type":"output_text","text":"half"}]}]}}"#,
            Stop::MaxTokens,
        ),
        (
            r#"{"type":"response.completed","response":{"id":"resp_4","model":"gpt-5.2","status":"completed","output":[{"type":"message","role":"assistant","content":[{"type":"refusal","refusal":"I cannot help with that"}]}]}}"#,
            Stop::Declined("I cannot help with that".to_owned()),
        ),
    ] {
        let server = Server::streaming(&[frame]);
        let model = server.responses("gpt-5.2", ResponsesDialect::Codex);
        let response = answer(&model, &model.chat().user("hi").build())
            .await
            .expect("stream should finish");
        assert_eq!(response.stop(), &stop);
    }
}
