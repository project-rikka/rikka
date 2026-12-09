use rikka_mcp::protocol::{CallToolResult, ContentBlock};
use rikka_tool::{Image, Reply};

#[test]
fn replies_cross_the_wire_with_their_pictures() {
    let sent = Reply::new("rendered")
        .image(Image::png(vec![1, 2, 3]))
        .display(Image::png(vec![4, 5]));
    let result = CallToolResult::from_answer(Ok(sent));
    let audiences: Vec<bool> = result
        .content
        .iter()
        .filter_map(|block| match block {
            ContentBlock::Image { annotations, .. } => Some(
                annotations
                    .as_ref()
                    .is_some_and(|annotations| annotations.is_only_for_user()),
            ),
            _ => None,
        })
        .collect();
    assert_eq!(audiences, [false, true]);

    let wire = serde_json::to_value(&result).expect("the result should encode");
    let received: CallToolResult = serde_json::from_value(wire).expect("the result should decode");
    let reply = received.into_reply().expect("the call should succeed");
    assert_eq!(reply.text(), "rendered");
    assert_eq!(reply.images(), [Image::png(vec![1, 2, 3])]);
    assert_eq!(reply.displayed_images(), [Image::png(vec![4, 5])]);
}

#[test]
fn failures_cross_the_wire() {
    let refused = CallToolResult::from_answer(Err(String::from("no window is open")));
    assert!(refused.is_failed());
    assert_eq!(refused.into_reply(), Err(String::from("no window is open")));

    let silent = CallToolResult {
        is_error: Some(true),
        ..CallToolResult::default()
    };
    assert!(silent.into_reply().is_err());

    let pictured =
        CallToolResult::from_answer(Ok(Reply::new("half").image(Image::png(vec![9])).failed()));
    let reply = pictured
        .into_reply()
        .expect("a failed call with pictures keeps them");
    assert!(reply.is_failed());
    assert_eq!(reply.images().len(), 1);
}
