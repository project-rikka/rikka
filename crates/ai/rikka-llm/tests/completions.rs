use rikka_llm::wire::CompletionsDialect;
use rikka_llm::{Content, Effort, Image, Message, ToolResult, ToolUse};
use serde_json::json;

use rikka_test_llm::Server;

use crate::support::{answer, sent};

#[tokio::test]
async fn conversation_maps_to_messages() {
    let server = Server::streaming(&[]);
    let model = server.completions("gemini-3-pro", CompletionsDialect::Compatible);
    let request = model
        .chat()
        .system("be brief")
        .effort(Effort::XHigh)
        .max_tokens(1024)
        .user(vec![
            Content::text("what is this"),
            Content::Image(Image::png([0x89, 0x50])),
        ])
        .assistant(vec![
            Content::text("checking"),
            Content::ToolUse(ToolUse::new(
                "call_1",
                "get_weather",
                json!({ "location": "Tokyo" }),
            )),
        ])
        .message(Message::tool_results([
            ToolResult::new("call_1", "28C").image(Image::png([0x89])),
            ToolResult::new("call_2", "and here"),
        ]))
        .build();
    let body = sent(&model, &request, &server).await;

    assert_eq!(body["stream"], json!(true));
    assert_eq!(body["stream_options"], json!({ "include_usage": true }));
    assert_eq!(body["reasoning_effort"], json!("xhigh"));
    assert_eq!(body["max_completion_tokens"], json!(1024));
    let messages = &body["messages"];
    assert_eq!(
        messages[0],
        json!({ "role": "system", "content": "be brief" })
    );
    assert_eq!(
        messages[1]["content"][0],
        json!({ "type": "text", "text": "what is this" })
    );
    assert_eq!(
        messages[1]["content"][1]["image_url"]["url"],
        json!("data:image/png;base64,iVA=")
    );
    assert_eq!(messages[2]["content"], json!("checking"));
    assert_eq!(messages[2]["tool_calls"][0]["id"], json!("call_1"));
    assert_eq!(
        messages[2]["tool_calls"][0]["function"]["arguments"],
        json!(r#"{"location":"Tokyo"}"#)
    );
    assert_eq!(
        messages[3],
        json!({ "role": "tool", "tool_call_id": "call_1", "content": "28C" })
    );
    assert_eq!(messages[4]["role"], json!("tool"));
    assert_eq!(messages[5]["role"], json!("user"));
    assert_eq!(messages[5]["content"][0]["type"], json!("image_url"));
}

#[tokio::test]
async fn error_chunk_becomes_error() {
    let server =
        Server::streaming(&[r#"{"error":{"message":"model is loading","type":"server_error"}}"#]);
    let model = server.completions("m", CompletionsDialect::Compatible);
    let error = answer(&model, &model.chat().user("hi").build())
        .await
        .expect_err("the stream carried a failure");

    assert_eq!(
        error.to_string(),
        "provider rejected the request: model is loading"
    );
}
