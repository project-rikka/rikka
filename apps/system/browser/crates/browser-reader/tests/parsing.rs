use browser_reader::{Block, Error, Inline, Limit, parse};
use serde_json::{Value, json};

fn paragraph(text: &str) -> Value {
    json!({ "type": "paragraph", "content": [{ "type": "text", "text": text }] })
}

fn answer(blocks: Value) -> Value {
    json!({ "readable": true, "title": "Title", "blocks": blocks })
}

#[test]
fn rejects_malformed_answers() {
    assert!(matches!(
        parse(&json!("text")),
        Err(Error::Malformed("answer"))
    ));
    assert!(matches!(
        parse(&json!({ "readable": true, "blocks": [] })),
        Err(Error::Malformed("title"))
    ));
    assert!(matches!(
        parse(&json!({ "readable": true, "title": 5, "blocks": [] })),
        Err(Error::Malformed("title"))
    ));
    assert!(matches!(
        parse(&answer(json!([{ "type": "script", "text": "x" }]))),
        Err(Error::Malformed("block type"))
    ));
    assert!(matches!(
        parse(&answer(
            json!([{ "type": "paragraph", "content": [{ "type": "html", "html": "<b>" }] }])
        )),
        Err(Error::Malformed("inline type"))
    ));
    assert!(matches!(
        parse(&answer(json!({ "type": "paragraph" }))),
        Err(Error::Malformed("blocks"))
    ));
}

#[test]
fn unsafe_links_keep_text() {
    let article = parse(&answer(json!([{
        "type": "paragraph",
        "content": [
            { "type": "text", "text": "safe", "href": "https://example.com/" },
            { "type": "text", "text": " evil", "href": "javascript:alert(1)" },
            { "type": "text", "text": " data", "href": "data:text/html,<script>alert(1)</script>" }
        ]
    }])))
    .expect("parse answer with unsafe links");
    let Block::Paragraph(content) = &article.blocks()[0] else {
        panic!("expected paragraph");
    };
    let links = content
        .iter()
        .map(|inline| match inline {
            Inline::Text(run) => run.link.as_ref().map(|link| link.as_str().to_owned()),
            Inline::Break => None,
        })
        .collect::<Vec<_>>();
    assert_eq!(links, [Some("https://example.com/".to_owned()), None, None]);
}

#[test]
fn rejects_deep_nesting() {
    let mut blocks = json!([paragraph("deep")]);
    for _ in 0..10 {
        blocks = json!([{ "type": "quote", "blocks": blocks }]);
    }
    assert!(matches!(
        parse(&answer(blocks)),
        Err(Error::TooLarge(Limit::Nesting))
    ));
}

#[test]
fn strips_control_characters() {
    let article = parse(&answer(json!([paragraph("a\u{0}b\u{1b}c")]))).expect("parse answer");
    let Block::Paragraph(content) = &article.blocks()[0] else {
        panic!("expected paragraph");
    };
    let Inline::Text(run) = &content[0] else {
        panic!("expected text run");
    };
    assert_eq!(run.text, "a b c");
}
