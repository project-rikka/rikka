use rikka_mcp::protocol::{header_value, param_headers};
use serde_json::{Map, Value, json};

fn schema(value: Value) -> Map<String, Value> {
    value
        .as_object()
        .cloned()
        .expect("schema should be an object")
}

#[test]
fn header_values_follow_encoding_table() {
    let cases = [
        ("us-west1", "us-west1"),
        ("Hello, 世界", "=?base64?SGVsbG8sIOS4lueVjA==?="),
        (" padded ", "=?base64?IHBhZGRlZCA=?="),
        ("line1\nline2", "=?base64?bGluZTEKbGluZTI=?="),
        ("=?base64?literal?=", "=?base64?PT9iYXNlNjQ/bGl0ZXJhbD89?="),
    ];
    for (value, expected) in cases {
        assert_eq!(header_value(value), expected, "{value:?}");
    }
}

#[test]
fn param_headers_reach_nested_primitives() {
    let headers = param_headers(&schema(json!({
        "type": "object",
        "properties": {
            "region": { "type": "string", "x-mcp-header": "Region" },
            "query": { "type": "string" },
            "options": { "type": "object", "properties": {
                "dry": { "type": "boolean", "x-mcp-header": "Dry-Run" },
            } },
        },
    })))
    .expect("the schema should be valid");
    let arguments = schema(json!({ "region": "eu", "options": { "dry": true } }));
    let written: Vec<(String, Option<String>)> = headers
        .iter()
        .map(|header| (header.header_name(), header.value(&arguments)))
        .collect();
    assert_eq!(
        written,
        [
            (String::from("Mcp-Param-Region"), Some(String::from("eu"))),
            (
                String::from("Mcp-Param-Dry-Run"),
                Some(String::from("true"))
            ),
        ]
    );
}

#[test]
fn param_headers_refuse_invalid_marks() {
    let invalid = [
        json!({ "properties": { "a": { "type": "number", "x-mcp-header": "A" } } }),
        json!({ "properties": { "a": { "type": "string", "x-mcp-header": "" } } }),
        json!({ "properties": { "a": { "type": "string", "x-mcp-header": "Bad Name" } } }),
        json!({ "properties": {
            "a": { "type": "string", "x-mcp-header": "Same" },
            "b": { "type": "string", "x-mcp-header": "same" },
        } }),
        json!({ "properties": { "list": { "type": "array",
            "items": { "type": "string", "x-mcp-header": "Item" } } } }),
        json!({ "anyOf": [{ "properties": { "a": { "type": "string", "x-mcp-header": "A" } } }] }),
    ];
    for case in invalid {
        assert!(param_headers(&schema(case.clone())).is_err(), "{case}");
    }
    assert!(
        param_headers(&schema(json!({ "properties": { "a": {
            "type": "string", "enum": [{ "x-mcp-header": "data" }],
        } } })))
        .is_ok()
    );
}
