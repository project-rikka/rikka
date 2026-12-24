use rikka_test_property::{Property, Source, check};
use rikka_translate::{Job, Node, OutputNode, Translator, Unit};

use crate::support::{Fake, japanese, translated};

const PIECES: [&str; 12] = [
    "Hello",
    " ",
    "<b>",
    "</a>",
    "<a i=0>",
    "&amp;",
    "&",
    "src/main.rs",
    "https://a.b/c?d=1",
    "\n",
    "日本語",
    "\"'",
];

fn text(source: &mut Source) -> String {
    match source.chance(0.3) {
        true => source.string(1..=8),
        false => source.vec(1..=4, |source| source.pick(&PIECES)).concat(),
    }
}

fn nodes(source: &mut Source, next: &mut u32, depth: usize) -> Vec<Node> {
    source.vec(0..=4, |source| match source.below(4) {
        0 if depth < 4 => {
            let id = std::mem::replace(next, *next + 1);
            Node::Element {
                id,
                nodes: nodes(source, next, depth + 1),
            }
        }
        1 => Node::Keep {
            id: std::mem::replace(next, *next + 1),
            text: text(source),
        },
        _ => Node::Text(text(source)),
    })
}

fn unit(source: &mut Source) -> Vec<Node> {
    let mut unit = nodes(source, &mut 0, 0);
    unit.push(Node::Text("Hello".to_owned()));
    unit
}

fn translation(nodes: Vec<Node>, fake: &Fake) -> Vec<OutputNode> {
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .expect("a runtime");
    let unit = Unit::new(nodes).expect("a valid unit").preformatted();
    let translator = Translator::new().expect("create translator");
    let job = Job::new(japanese(), vec![unit]);
    let translation = runtime
        .block_on(translator.translate(fake, job))
        .expect("translate");
    translation
        .outputs
        .into_iter()
        .next()
        .expect("one output")
        .nodes
}

fn flat(nodes: &[Node], out: &mut Vec<OutputNode>) {
    for node in nodes {
        let node = match node {
            Node::Text(text) => {
                match out.last_mut() {
                    Some(OutputNode::Text(last)) => last.push_str(text),
                    _ => out.push(OutputNode::Text(text.clone())),
                }
                continue;
            }
            Node::Keep { id, .. } => OutputNode::Keep(*id),
            Node::Element { id, nodes } => {
                let mut inner = Vec::new();
                flat(nodes, &mut inner);
                OutputNode::Element {
                    id: *id,
                    nodes: inner,
                }
            }
        };
        out.push(node);
    }
}

fn ids(nodes: &[OutputNode], out: &mut Vec<u32>) {
    for node in nodes {
        match node {
            OutputNode::Text(_) => {}
            OutputNode::Keep(id) => out.push(*id),
            OutputNode::Element { id, nodes } => {
                out.push(*id);
                ids(nodes, out);
            }
        }
    }
}

#[test]
fn any_text_survives_a_service_that_changes_nothing() {
    check(unit, |nodes| {
        let echo = Fake::new(|strings| {
            Ok(strings
                .iter()
                .map(|string| translated((*string).to_owned(), "en"))
                .collect())
        });
        let mut expected = Vec::new();
        flat(&nodes, &mut expected);
        assert_eq!(translation(nodes, &echo), expected);
    });
}

#[test]
fn any_answer_keeps_every_marked_part_once() {
    Property::new().cases(512).check(
        |source| {
            let nodes = unit(source);
            let answer = source
                .vec(0..=12, |source| match source.below(3) {
                    0 => format!("<a i={}>", source.below(8)),
                    1 => source
                        .pick(&["</a>", "</code>", "<code i=1>", "<pre>", "<br>"])
                        .to_owned(),
                    _ => text(source),
                })
                .concat();
            (nodes, answer)
        },
        |(nodes, answer)| {
            let mut expected = Vec::new();
            flat(&nodes, &mut expected);
            let service =
                Fake::new(move |strings| Ok(vec![translated(answer.clone(), "en"); strings.len()]));
            let (mut before, mut after) = (Vec::new(), Vec::new());
            ids(&expected, &mut before);
            ids(&translation(nodes, &service), &mut after);
            before.sort_unstable();
            after.sort_unstable();
            assert_eq!(after, before);
        },
    );
}
