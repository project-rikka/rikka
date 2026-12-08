use browser_devtools::{
    ActorEvent, ActorId, ConsoleCall, Grip, LongString, PageError, PauseState, Request,
    ResourceChange, ResourceKind, StyleSheetForm, TargetForm, TargetKind, resource_changes,
};
use serde_json::json;

fn event(kind: &str, array: serde_json::Value) -> ActorEvent {
    ActorEvent {
        actor: ActorId::from("target1"),
        kind: kind.into(),
        packet: json!({ "from": "target1", "type": kind, "array": array }),
    }
}

#[test]
fn resource_arrays_split_by_kind() {
    let changes = resource_changes(&event(
        "resources-available-array",
        json!([
            ["console-message", [{ "level": "log" }]],
            ["unknown-kind", [{}]],
            ["network-event", [{ "resourceId": 7 }, { "resourceId": 8 }]],
        ]),
    ));
    assert_eq!(changes.len(), 2);
    assert!(
        matches!(&changes[0], ResourceChange::Available(ResourceKind::ConsoleMessage, items) if items.len() == 1)
    );
    assert!(
        matches!(&changes[1], ResourceChange::Available(ResourceKind::NetworkEvent, items) if items.len() == 2)
    );
}

#[test]
fn resource_updates_carry_ids() {
    let changes = resource_changes(&event(
        "resources-updated-array",
        json!([["network-event", [{ "resourceId": 7, "resourceUpdates": { "status": "200" } }]]]),
    ));
    let [ResourceChange::Updated(ResourceKind::NetworkEvent, updates)] = changes.as_slice() else {
        panic!("expected one network update, got {changes:?}");
    };
    assert_eq!(updates[0].resource_id, "7");
    assert_eq!(updates[0].updates["status"], "200");
}

#[test]
fn grips_decode_every_value_kind() {
    let cases = [
        (json!({ "type": "undefined" }), Grip::Undefined),
        (json!(null), Grip::Null),
        (json!(true), Grip::Boolean(true)),
        (json!(2.5), Grip::Number(2.5)),
        (json!({ "type": "NaN" }), Grip::NaN),
        (json!({ "type": "-Infinity" }), Grip::NegativeInfinity),
        (json!({ "type": "-0" }), Grip::NegativeZero),
        (
            json!({ "type": "BigInt", "text": "12" }),
            Grip::BigInt("12".into()),
        ),
        (
            json!("text"),
            Grip::String(LongString::Short("text".into())),
        ),
        (
            json!({ "type": "symbol", "name": "tag" }),
            Grip::Symbol {
                name: Some("tag".into()),
            },
        ),
    ];
    for (wire, expected) in cases {
        assert_eq!(Grip::from_value(&wire), expected, "decoding {wire}");
    }
    let object = Grip::from_value(&json!({
        "type": "object",
        "actor": "obj1",
        "class": "Array",
        "ownPropertyLength": 3,
        "preview": { "kind": "ArrayLike", "length": 2 },
    }));
    let object = object.object().expect("object grip");
    assert_eq!(object.class, "Array");
    assert_eq!(object.preview_kind(), Some("ArrayLike"));
    let long = Grip::from_value(
        &json!({ "type": "longString", "actor": "s1", "length": 20000, "initial": "abc" }),
    );
    assert!(long.is_expandable());
}

#[test]
fn network_requests_follow_updates() {
    let mut request = Request::from_resource(&json!({
        "resourceId": 42,
        "actor": "netEvent1",
        "method": "POST",
        "url": "https://example.com/api",
        "isXHR": true,
        "cause": { "type": "fetch" },
        "timeStamp": 1000.0,
    }))
    .expect("request decodes");
    assert_eq!(request.id, "42");
    assert_eq!(request.cause, "fetch");
    request.apply(
        &json!({ "status": "201", "statusText": "Created", "mimeType": "application/json" }),
    );
    request.apply(&json!({ "contentSize": 120, "transferredSize": 300 }));
    request.apply(&json!({ "totalTime": 48.5 }));
    assert_eq!(request.status.as_deref(), Some("201"));
    assert_eq!(request.transferred_size, Some(300));
    assert!(request.complete);
}

#[test]
fn console_resources_decode() {
    let call = ConsoleCall::from_resource(&json!({
        "arguments": ["a", 1],
        "level": "warn",
        "filename": "https://example.com/app.js",
        "lineNumber": 10,
        "columnNumber": 4,
        "timeStamp": 5.0,
        "counter": { "label": "default", "count": 2 },
    }));
    assert_eq!(call.level, "warn");
    assert_eq!(call.arguments.len(), 2);
    assert_eq!(call.counter.and_then(|counter| counter.count), Some(2));
    let error = PageError::from_resource(&json!({
        "pageError": {
            "errorMessage": "x is not defined",
            "errorMessageName": "JSMSG_NOT_DEFINED",
            "sourceName": "https://example.com/app.js",
            "lineNumber": 3,
            "columnNumber": 1,
            "category": "content javascript",
            "error": true,
            "warning": false,
            "stacktrace": [{ "filename": "https://example.com/app.js", "lineNumber": 3, "columnNumber": 1, "functionName": "run" }],
        }
    }));
    assert!(error.error);
    assert_eq!(error.message.initial(), "x is not defined");
    assert_eq!(error.stacktrace[0].function_name.as_deref(), Some("run"));
}

#[test]
fn pause_states_and_targets_decode() {
    let pause = PauseState::from_resource(&json!({
        "state": "paused",
        "why": { "type": "breakpoint" },
        "frame": { "actor": "frame1", "type": "call", "displayName": "run", "where": { "actor": "source1", "line": 4, "column": 2 } },
    }))
    .expect("paused state");
    assert_eq!(pause.why, "breakpoint");
    assert_eq!(
        pause
            .frame
            .and_then(|frame| frame.location)
            .map(|location| location.line),
        Some(4)
    );
    assert!(PauseState::from_resource(&json!({ "state": "resumed" })).is_none());
    let target = TargetForm::from_value(&json!({
        "actor": "target1",
        "targetType": "frame",
        "isTopLevelTarget": true,
        "url": "https://example.com/",
        "consoleActor": "console1",
    }))
    .expect("target decodes");
    assert_eq!(target.kind, TargetKind::Frame);
    assert_eq!(
        target.scoped("consoleActor"),
        Some(ActorId::from("console1"))
    );
}

#[test]
fn style_sheet_labels_name_their_source() {
    let sheet = StyleSheetForm::from_resource(&json!({
        "resourceId": "stylesheet:3",
        "href": "https://example.com/css/site.css",
        "styleSheetIndex": 0,
    }))
    .expect("sheet decodes");
    assert_eq!(sheet.label("inline"), "site.css");
    let inline = StyleSheetForm::from_resource(
        &json!({ "resourceId": "stylesheet:4", "styleSheetIndex": 2 }),
    )
    .expect("inline sheet decodes");
    assert_eq!(inline.label("<inline>"), "<inline> #3");
}
