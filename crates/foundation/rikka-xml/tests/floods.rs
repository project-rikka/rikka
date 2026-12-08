use rikka_xml::{parse, parse_lenient};

const NAMESPACE_BYTES: usize = 256 << 10;
const CHILDREN: usize = 100_000;
const PREFIXES: usize = 20_000;
const ATTRIBUTES: usize = 300_000;
const DECLARATIONS: usize = 1_000_000;

#[test]
fn an_escaped_namespace_is_shared_by_every_element_it_covers() {
    let uri = "n".repeat(NAMESPACE_BYTES);
    let source = format!(
        r#"<root xmlns="{uri}&amp;">{}</root>"#,
        "<leaf/>".repeat(CHILDREN)
    );
    let root = parse(&source).expect("well formed");
    let expected = format!("{uri}&");

    assert_eq!(root.children().count(), CHILDREN);
    for leaf in [root.children().next(), root.children().last()] {
        assert_eq!(leaf.and_then(|leaf| leaf.namespace()), Some(&*expected));
    }
}

#[test]
fn many_declared_prefixes_resolve_to_the_innermost_declaration() {
    let declared: String = (0..PREFIXES)
        .map(|index| format!(r#" xmlns:p{index}="outer{index}""#))
        .collect();
    let source = format!(
        r#"<root{declared}><shadow xmlns:p7="inner">{}</shadow><p7:after/></root>"#,
        "<p7:leaf/><leaf/>".repeat(CHILDREN)
    );
    let root = parse(&source).expect("well formed");
    let shadow = root.children().next().expect("first child");
    let after = root.children().last().expect("last child");

    assert_eq!(shadow.children().count(), 2 * CHILDREN);
    let mut leaves = shadow.children();
    assert_eq!(
        leaves.next().and_then(|leaf| leaf.namespace()),
        Some("inner")
    );
    assert_eq!(leaves.next().and_then(|leaf| leaf.namespace()), None);
    assert_eq!(after.namespace(), Some("outer7"));
}

#[test]
fn attribute_floods_keep_every_attribute_and_report_repeats() {
    let attributes: String = (0..ATTRIBUTES)
        .map(|index| format!(r#" a{index}="{index}""#))
        .collect();
    let distinct = format!("<root{attributes}/>");
    let root = parse(&distinct).expect("well formed");

    assert_eq!(root.attributes().count(), ATTRIBUTES);
    assert_eq!(root.attribute("a299999"), Some("299999"));

    let repeated = format!(r#"<root{attributes} a7="again"/>"#);
    assert!(parse(&repeated).is_err());
    assert!(parse_lenient(&repeated).is_some());
}

#[test]
fn declaration_floods_are_skipped() {
    let source = format!("{}<root/>", "<!a>".repeat(DECLARATIONS));

    assert_eq!(parse(&source).expect("well formed").name(), "root");
}
