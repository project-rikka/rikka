use browser_translate::{Job, Node, Output, OutputNode, Translator, Unit};
use rikka_languages::Language;

use crate::support::{Fake, echo_upper, japanese, text, translated};

fn translator() -> Translator {
    Translator::new().expect("create translator")
}

#[tokio::test]
async fn units_round_trip_through_dialect() {
    let fake = Fake::new(echo_upper);
    let units = vec![
        text("Hello world"),
        Unit::new(vec![
            Node::Text("Hello ".into()),
            Node::Element {
                id: 0,
                nodes: vec![Node::Text("there".into())],
            },
        ])
        .expect("a valid unit"),
        text("   "),
    ];
    let translation = translator()
        .translate(&fake, Job::new(japanese(), units))
        .await
        .expect("translate");
    assert_eq!(
        translation.outputs,
        [
            Output {
                nodes: vec![OutputNode::Text("こんにちは world".into())]
            },
            Output {
                nodes: vec![
                    OutputNode::Text("こんにちは ".into()),
                    OutputNode::Element {
                        id: 0,
                        nodes: vec![OutputNode::Text("there".into())]
                    }
                ]
            },
            Output {
                nodes: vec![OutputNode::Text("   ".into())]
            },
        ]
    );
    assert_eq!(translation.detected, Language::lookup("en"));
    assert_eq!(
        fake.sent(),
        [(
            vec![
                "Hello world".to_owned(),
                "Hello <a i=0>there</a>".to_owned()
            ],
            "ja"
        )]
    );
}

#[tokio::test]
async fn protected_identifiers_round_trip() {
    let fake = Fake::new(|_| {
        Ok(vec![translated(
            "<code i=0 translate=\"no\">src/main.rs</code>を開く".to_owned(),
            "en",
        )])
    });
    let translation = translator()
        .translate(&fake, Job::new(japanese(), vec![text("Open src/main.rs")]))
        .await
        .expect("translate");
    assert_eq!(
        translation.outputs,
        [Output {
            nodes: vec![OutputNode::Text("src/main.rsを開く".into())]
        }]
    );
    assert_eq!(
        fake.sent()[0].0,
        ["Open <code i=0 translate=\"no\">src/main.rs</code>"]
    );
}
