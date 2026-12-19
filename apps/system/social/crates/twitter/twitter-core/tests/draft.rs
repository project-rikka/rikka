use twitter_core::{Draft, PollDraft, weighted_length};

#[test]
fn weighted_length_follows_twitter_text_weights() {
    let cases = [
        ("hello", 5),
        ("こんにちは", 10),
        ("see https://example.com/a/very/long/path?with=query", 27),
        ("👨‍👩‍👧", 2),
        ("café", 4),
        ("", 0),
    ];
    for (text, expected) in cases {
        assert_eq!(weighted_length(text), expected, "{text}");
    }
}

#[test]
fn draft_needs_content_and_a_complete_poll() {
    let mut draft = Draft::default();
    assert!(!draft.is_sendable(280));
    draft.text = "a poll".to_owned();
    assert!(draft.is_sendable(280));
    draft.poll = Some(PollDraft {
        choices: vec!["yes".to_owned(), " ".to_owned()],
        minutes: 60,
    });
    assert!(!draft.is_sendable(280));
    draft.poll = Some(PollDraft {
        choices: vec!["yes".to_owned(), "no".to_owned()],
        minutes: 60,
    });
    assert!(draft.is_sendable(280));
    draft.text = "あ".repeat(141);
    assert!(!draft.is_sendable(280));
}
