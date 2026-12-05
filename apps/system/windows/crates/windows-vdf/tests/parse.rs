use windows_vdf::{Error, ErrorKind, Object, Value};

fn parse(text: &str) -> Object {
    text.parse().expect("document parses")
}

fn failure(text: &str) -> Error {
    text.parse::<Object>().expect_err("document is rejected")
}

#[test]
fn nested_objects_resolve_by_key() {
    let root =
        parse("\"manifest\"\n{\n\t\"version\"\t\"2\"\n\t\"inner\" { \"key\" \"value\" }\n}\n");

    let manifest = root.object("manifest").expect("manifest object");
    assert_eq!(manifest.text("version"), Some("2"));
    assert_eq!(
        root.get("manifest")
            .and_then(Value::as_object)
            .and_then(|manifest| manifest.object("inner"))
            .and_then(|inner| inner.text("key")),
        Some("value")
    );
}

#[test]
fn unquoted_tokens_and_comments_are_read() {
    let root = parse("// leading\nkey value // trailing\nother \"x//y\"\nslash a/b\n");

    assert_eq!(root.text("key"), Some("value"));
    assert_eq!(root.text("other"), Some("x//y"));
    assert_eq!(root.text("slash"), Some("a/b"));
}

#[test]
fn escapes_decode_and_unknown_ones_stay() {
    let root = parse(r#""text" "a\"b\\c\nd\te\q""#);

    assert_eq!(root.text("text"), Some("a\"b\\c\nd\te\\q"));
}

#[test]
fn duplicate_keys_keep_their_order() {
    let root = parse("\"k\" \"1\"\n\"other\" \"x\"\n\"K\" \"2\"\n");

    let values: Vec<&str> = root.get_all("k").filter_map(Value::as_text).collect();
    assert_eq!(values, ["1", "2"]);
    assert_eq!(root.len(), 3);
    assert_eq!(root.entries()[2].key, "K");
}

#[test]
fn byte_order_mark_is_skipped() {
    assert_eq!(parse("\u{feff}\"a\" \"b\"").text("a"), Some("b"));
}

#[test]
fn real_compatibility_tool_file_parses() {
    let text = std::fs::read_to_string(
        "apps/system/windows/crates/windows-vdf/tests/data/compatibilitytool.vdf",
    )
    .expect("fixture is readable");

    let tool = parse(&text)
        .object("compatibilitytools")
        .and_then(|tools| tools.object("compat_tools"))
        .and_then(|tools| tools.object("proton-EM-10.0-37-HDR-proton"))
        .cloned()
        .expect("tool entry");
    assert_eq!(tool.text("install_path"), Some("."));
    assert_eq!(tool.text("display_name"), Some("proton-EM-10.0-37-HDR"));
    assert_eq!(tool.text("to_oslist"), Some("linux"));
}

#[test]
fn malformed_documents_report_positions() {
    let cases = [
        ("\"a\" \"b", 1, 5, ErrorKind::UnterminatedString),
        ("\"a\" \"b\"\n}", 2, 1, ErrorKind::UnmatchedClose),
        ("\"a\"\n  {\n\"b\" \"c\"\n", 2, 3, ErrorKind::UnclosedObject),
        ("{ }", 1, 1, ErrorKind::MissingKey),
        (
            "\"a\" { \"b\" }",
            1,
            7,
            ErrorKind::MissingValue("b".to_owned()),
        ),
        ("\"a\"", 1, 1, ErrorKind::MissingValue("a".to_owned())),
        ("\"a\" \"b\" [$WIN32]", 1, 9, ErrorKind::Conditional),
    ];

    for (text, line, column, kind) in cases {
        assert_eq!(failure(text), Error { line, column, kind }, "{text:?}");
    }
}

#[test]
fn deep_nesting_is_rejected() {
    let text = "a {".repeat(100) + &"}".repeat(100);

    assert_eq!(failure(&text).kind, ErrorKind::TooDeep(64));
}
