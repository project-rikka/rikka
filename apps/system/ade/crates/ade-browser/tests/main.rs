use ade_browser::{After, KIT, Look, MouseButton, Order, Step, Target, order};
use rikka_tool::json;
use rikka_types::Point;

#[test]
fn addresses_are_completed_as_a_browser_does() {
    for (typed, opened) in [
        ("example.com/a?b", "https://example.com/a?b"),
        ("localhost:3000", "http://localhost:3000"),
        ("127.0.0.1/x", "http://127.0.0.1/x"),
        ("/tmp/page.html", "file:///tmp/page.html"),
        ("http://plain.test", "http://plain.test"),
        ("about:blank", "about:blank"),
    ] {
        assert_eq!(
            order("Open", json!({ "url": typed })),
            Ok(Order::Open {
                url: opened.to_owned(),
                new_tab: false
            })
        );
    }
    assert!(order("Open", json!({ "url": "two words" })).is_err());
}

#[test]
fn steps_are_read_whole_or_refused_with_every_reason() {
    assert_eq!(
        order(
            "Act",
            json!({
                "steps": [
                    { "op": "click", "target": [12, 30], "button": "right", "modifiers": "ctrl+shift" },
                    { "op": "type", "target": "e4", "text": "tea", "submit": true },
                ],
                "then": "picture",
            })
        ),
        Ok(Order::Act {
            tab: None,
            steps: vec![
                Step::Click {
                    target: Target::Point(Point::new(12.0, 30.0)),
                    button: MouseButton::Right,
                    count: 1,
                    modifiers: 2 | 8,
                },
                Step::Type {
                    target: Some("e4".to_owned()),
                    text: "tea".to_owned(),
                    keep: false,
                    submit: true,
                },
            ],
            after: After::Look(Look::Picture { region: None }),
        })
    );
    let refused = order(
        "Act",
        json!({ "steps": [{ "op": "key", "keys": "ctrl+nothing" }, { "op": "leap" }] }),
    )
    .expect_err("neither step can be done");
    assert!(
        refused.contains("step 1 (key)") && refused.contains("step 2"),
        "{refused}"
    );
}

#[test]
fn the_kit_describes_every_tool() {
    let declared = KIT.declared().expect("the prompts fit their tools");
    let names: Vec<&str> = declared.iter().map(rikka_tool::Tool::name).collect();
    assert_eq!(names, ["Open", "Look", "Act", "Run", "Tabs"]);
}
