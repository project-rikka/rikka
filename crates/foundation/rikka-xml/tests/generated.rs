use rikka_test_property::{Source, check};
use rikka_xml::{Content, Element, parse, parse_lenient};

const LETTERS: [char; 8] = ['a', 'b', 'k', 'q', 'x', 'Z', '\u{e9}', '\u{65e5}'];
const TEXT: [char; 12] = [
    'a',
    ' ',
    'z',
    '.',
    '&',
    '<',
    '>',
    '"',
    '\'',
    ']',
    '\u{e9}',
    '\u{1f600}',
];
const DEPTH: usize = 4;

#[derive(Clone, Debug)]
enum Piece {
    Text(String),
    Cdata(String),
    Comment(String),
    Child(Node),
}

#[derive(Clone, Debug)]
struct Node {
    name: String,
    attributes: Vec<(String, String)>,
    pieces: Vec<Piece>,
}

fn name(source: &mut Source) -> String {
    let mut name: String = source.pick(&LETTERS).to_string();
    name.extend(source.vec(0..=4, |source| source.pick(&['a', '1', '-', '.', 'x'])));
    name
}

fn text(source: &mut Source) -> String {
    source
        .vec(0..=10, |source| source.pick(&TEXT))
        .into_iter()
        .collect()
}

fn node(source: &mut Source, depth: usize) -> Node {
    let element = name(source);
    let mut attributes: Vec<(String, String)> = Vec::new();
    for (key, value) in source.vec(0..=3, |source| (name(source), text(source))) {
        if !attributes.iter().any(|(known, _)| *known == key) && !key.starts_with("xml") {
            attributes.push((key, value));
        }
    }
    let pieces = source.vec(0..=5, |source| {
        match source.below(if depth == 0 { 3 } else { 5 }) {
            0 => Piece::Text(text(source)),
            1 => Piece::Cdata(text(source).replace(']', ")")),
            2 => Piece::Comment(text(source).replace('-', "~")),
            _ => Piece::Child(node(source, depth - 1)),
        }
    });
    Node {
        name: element,
        attributes,
        pieces,
    }
}

fn escaped(source: &mut Source, text: &str, quote: char) -> String {
    text.chars()
        .map(|letter| match letter {
            '&' | '<' | '>' => match source.bool() {
                true => format!("&#x{:x};", u32::from(letter)),
                false => match letter {
                    '&' => "&amp;".to_owned(),
                    '<' => "&lt;".to_owned(),
                    _ => "&gt;".to_owned(),
                },
            },
            _ if letter == quote => match quote {
                '"' => "&quot;".to_owned(),
                _ => "&apos;".to_owned(),
            },
            _ if source.chance(0.05) => format!("&#{};", u32::from(letter)),
            _ => letter.to_string(),
        })
        .collect()
}

fn write(source: &mut Source, node: &Node, out: &mut String) {
    out.push('<');
    out.push_str(&node.name);
    for (key, value) in &node.attributes {
        let quote = source.pick(&['"', '\'']);
        let spacing = source.pick(&[" ", "  ", "\n"]);
        out.push_str(&format!(
            "{spacing}{key}={quote}{}{quote}",
            escaped(source, value, quote)
        ));
    }
    if node.pieces.is_empty() && source.bool() {
        out.push_str("/>");
        return;
    }
    out.push('>');
    for piece in &node.pieces {
        match piece {
            Piece::Text(text) => out.push_str(&escaped(source, text, '<')),
            Piece::Cdata(text) => out.push_str(&format!("<![CDATA[{text}]]>")),
            Piece::Comment(text) => out.push_str(&format!("<!--{text}-->")),
            Piece::Child(child) => write(source, child, out),
        }
    }
    out.push_str(&format!("</{}>", node.name));
}

#[derive(Debug)]
struct Document {
    root: Node,
    source: String,
}

fn document(source: &mut Source) -> Document {
    let root = node(source, DEPTH);
    let mut written = String::new();
    if source.bool() {
        written.push_str("<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n");
    }
    if source.bool() {
        written.push_str("<!-- before -->\n");
    }
    write(source, &root, &mut written);
    Document {
        root,
        source: written,
    }
}

fn direct_text(element: &Element<'_>) -> String {
    element
        .contents()
        .filter_map(|content| match content {
            Content::Text(text) => Some(text),
            Content::Element(_) => None,
        })
        .collect()
}

fn assert_matches(element: &Element<'_>, node: &Node, source: &str) {
    assert_eq!(element.name(), node.name);
    let mut attributes: Vec<(&str, &str)> = element
        .attributes()
        .map(|(_, name, value)| (name, value))
        .collect();
    attributes.sort_unstable();
    let mut expected: Vec<(&str, &str)> = node
        .attributes
        .iter()
        .map(|(name, value)| (name.as_str(), value.as_str()))
        .collect();
    expected.sort_unstable();
    assert_eq!(attributes, expected);
    let text: String = node
        .pieces
        .iter()
        .filter_map(|piece| match piece {
            Piece::Text(text) | Piece::Cdata(text) => Some(text.as_str()),
            _ => None,
        })
        .collect();
    assert_eq!(direct_text(element), text);
    let spanned = &source[element.range()];
    assert!(spanned.starts_with(&format!("<{}", node.name)) && spanned.ends_with('>'));
    let children: Vec<&Node> = node
        .pieces
        .iter()
        .filter_map(|piece| match piece {
            Piece::Child(child) => Some(child),
            _ => None,
        })
        .collect();
    let parsed: Vec<&Element<'_>> = element.children().collect();
    assert_eq!(parsed.len(), children.len());
    for (element, node) in parsed.into_iter().zip(children) {
        assert_matches(element, node, source);
    }
}

fn outline(element: &Element<'_>) -> String {
    let mut attributes: Vec<String> = element
        .attributes()
        .map(|(_, name, value)| format!("{name}={value:?}"))
        .collect();
    attributes.sort_unstable();
    let children: Vec<String> = element.children().map(outline).collect();
    format!(
        "{}[{}]{:?}({})",
        element.name(),
        attributes.join(","),
        direct_text(element),
        children.join(" ")
    )
}

#[test]
fn well_formed_documents_parse_to_their_tree_strictly_and_leniently() {
    check(document, |document| {
        let strict = parse(&document.source).expect("a well-formed document parses");
        assert_matches(&strict, &document.root, &document.source);
        let lenient = parse_lenient(&document.source).expect("lenient parsing succeeds");
        assert_eq!(outline(&lenient), outline(&strict));
    });
}

#[test]
fn damaged_documents_never_panic_and_lenient_agrees_where_strict_accepts() {
    check(
        |source| {
            let document = document(source);
            String::from_utf8_lossy(&source.mutate(document.source.as_bytes())).into_owned()
        },
        |damaged| {
            let lenient = parse_lenient(&damaged);
            if let Ok(strict) = parse(&damaged) {
                let lenient = lenient.expect("lenient parsing accepts what strict parsing does");
                assert_eq!(outline(&lenient), outline(&strict));
            }
        },
    );
}
