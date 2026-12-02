use ade_thread::{Round, Speaker, Thread};
use rikka_llm::{Role, Usage};

#[test]
fn transcript_starts_at_latest_summary() {
    let mut thread = Thread::new();
    thread.push_ask("what is in a.rs?");
    thread.answer_partial("halfway", Vec::new());
    thread.compact("they asked about a.rs");
    assert_eq!(thread.turns()[1].speaker(), Speaker::Summary);

    thread.answer("on it", Vec::new());
    thread.compact("the second");
    thread.record_usage(Usage {
        input: 100,
        output: 20,
        cache_read: 900,
        ..Usage::default()
    });
    thread.push_ask("and b.rs?");

    let transcript = thread.transcript("a-model");
    assert_eq!(transcript.len(), 1);
    let text = transcript[0].text();
    assert!(text.contains("the second"), "{text}");
    assert!(text.contains("and b.rs?"), "{text}");
    assert!(!text.contains("about a.rs"), "{text}");
    assert_eq!(thread.context_tokens(), 1_020);
    assert_eq!(thread.summary().context_tokens(), 1_020);
}

#[test]
fn notices_restore_at_original_position() {
    let looked: Round = serde_json::from_str(
        r#"{"said":"looking","calls":[{"id":"1","tool":"Bash","input":{},"output":"a"}],"notices":["job 1 ended","job 2 ended"]}"#,
    )
    .expect("round should parse");
    let closing: Round = serde_json::from_str(r#"{"said":"done","notices":["job 3 ended"]}"#)
        .expect("round should parse");
    let mut thread = Thread::new();
    thread.push_ask("go");
    thread.answer("all done", vec![looked, closing]);

    let transcript = thread.transcript("a-model");
    let roles: Vec<Role> = transcript.iter().map(|message| message.role()).collect();
    assert_eq!(
        roles,
        [
            Role::User,
            Role::Assistant,
            Role::User,
            Role::Assistant,
            Role::User,
            Role::Assistant
        ]
    );
    assert_eq!(transcript[2].content().len(), 2);
    assert_eq!(transcript[2].text(), "job 1 ended\njob 2 ended");
    assert_eq!(transcript[4].text(), "job 3 ended");
}
