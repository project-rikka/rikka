use rikka_html::{Article, Document, Escaped, Selector, Token, decode, tokens};
use rikka_test_property::{Source, check};
use url::Url;

const MARKUP: [&str; 14] = [
    "<p>",
    "</p>",
    "<a href=\"x\">",
    "<br/>",
    "<script>",
    "</script>",
    "<!--",
    "-->",
    "&amp;",
    "&#x41;",
    "<!DOCTYPE html>",
    "<ul><li>",
    "\"",
    "<",
];

fn name(source: &mut Source) -> String {
    source
        .vec(1..=6, |source| source.pick(&['a', 'b', 'd', 'k', 'q', 'x']))
        .into_iter()
        .collect()
}

#[test]
fn escaped_text_decodes_and_tokenizes_back_to_itself() {
    check(
        |source| source.string(0..=40),
        |text| {
            let escaped = Escaped(&text).to_string();
            assert!(!escaped.contains(['<', '>', '"', '\'']));
            assert_eq!(decode(&escaped), text);
            let seen: Vec<Token<'_>> = tokens(&escaped).collect();
            let joined: String = seen
                .iter()
                .map(|token| match token {
                    Token::Text(text) => text.as_ref(),
                    other => panic!("escaped text produced {other:?}"),
                })
                .collect();
            assert_eq!(joined, text);
        },
    );
}

#[test]
fn escaped_attribute_values_come_back_from_the_tag() {
    check(
        |source| {
            let attributes = source.vec(0..=4, |source| (name(source), source.string(0..=16)));
            (name(source), attributes)
        },
        |(tag, attributes)| {
            let written: String = attributes
                .iter()
                .map(|(name, value)| format!(" {name}=\"{}\"", Escaped(value)))
                .collect();
            let html = format!("<{tag}{written}>");
            let Some(Token::Open(open)) = tokens(&html).next() else {
                panic!("{html} is not an opening tag");
            };
            assert_eq!(open.name(), tag);
            for (name, value) in &attributes {
                let first = attributes.iter().find(|(known, _)| known == name).unwrap();
                assert_eq!(
                    open.attribute(name).as_deref(),
                    Some(first.1.as_str()),
                    "{name} = {value:?}"
                );
            }
        },
    );
}

#[test]
fn any_markup_parses_and_selects_without_panicking() {
    let address = Url::parse("https://example.com/").expect("address parses");
    check(
        |source| {
            source
                .vec(0..=24, |source| match source.chance(0.6) {
                    true => source.pick(&MARKUP).to_owned(),
                    false => source.string(0..=6),
                })
                .concat()
        },
        move |html| {
            let _ = tokens(&html).count();
            let document = Document::parse(&html);
            let _ = document.text().count();
            let _ = Article::read(&html, &address);
            for css in ["p", "a[href]", "ul > li", "x.k", "*"] {
                let selector = Selector::parse(css).expect("a supported selector");
                for element in document.select(&selector) {
                    let _ = (element.name(), element.text().count(), element.parent());
                }
            }
        },
    );
}
