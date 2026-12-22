use std::time::{Duration, Instant};

use rikka_html::{Document, tokens};

const REPEATS: usize = 200_000;
const PATIENCE: Duration = Duration::from_secs(10);

#[test]
fn hostile_pages_parse_promptly() {
    let hostile = [
        ("unfinished tags", "<a ".repeat(REPEATS)),
        ("unfinished quotes", "<a b=\"".repeat(REPEATS) + "'"),
        ("unfinished closings", "</a".repeat(REPEATS)),
        ("nested phrasing", "<b>".repeat(REPEATS)),
        ("nested blocks", "<div>".repeat(REPEATS)),
        (
            "nested tables",
            "<table><tr><td>".repeat(REPEATS / 10) + "x",
        ),
        ("nested lists", "<ul><li>".repeat(REPEATS / 10) + "x"),
    ];
    for (name, page) in hostile {
        let started = Instant::now();
        let document = Document::parse(&page);
        std::hint::black_box((document.to_markdown(), document.to_text()));
        let took = started.elapsed();
        assert!(took < PATIENCE, "{name} took {took:?}");
    }
}

#[test]
fn wide_spans_do_not_multiply_into_a_huge_table() {
    let wide = "<th colspan=1000>x".repeat(1000);
    let tall = "<tr><td rowspan=0>y<td>z".repeat(2000);
    let page = format!("<table><tr>{wide}{tall}</table>");
    let markdown = Document::parse(&page).to_markdown();
    assert!(markdown.len() < 8 * page.len(), "{} bytes", markdown.len());
    assert!(markdown.contains('x') && markdown.contains('z'));
}

#[test]
fn deep_nesting_keeps_every_text_in_order() {
    let deep = 2000;
    let page = "<div>".repeat(deep) + "in" + &"</div>".repeat(deep) + "<p>out</p>";
    let document = Document::parse(&page);
    assert_eq!(document.text().collect::<Vec<_>>(), ["in", "out"]);
    let outer = rikka_html::Selector::parse("p").expect("a selector");
    let out = document.select(&outer).next().expect("the paragraph");
    assert!(out.parent().is_none());
}

#[test]
fn a_tag_left_open_is_text() {
    let read: Vec<String> = tokens("1 <a href=\"x <b>bold</b>")
        .filter_map(|token| match token {
            rikka_html::Token::Text(text) => Some(text.into_owned()),
            _ => None,
        })
        .collect();
    assert_eq!(read, ["1 <a href=\"x ", "bold"]);
}
