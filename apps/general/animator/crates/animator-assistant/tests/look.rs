use animator_assistant::{
    Given, GraphEdits, GraphOp, KeySet, KeyTarget, LookKeys, NodeNames, NodeRef, Plug,
    apply_graph_edits, apply_keys,
};
use animator_look::{GraphRef, Look, shared_library};
use rikka_mmd::VmdCurve;
use rikka_shader_graph::NodeKind;

fn output(look: &Look) -> NodeRef {
    let id = look
        .world
        .body()
        .nodes()
        .iter()
        .find(|(_, node)| node.kind == NodeKind::Output)
        .map(|(id, _)| *id)
        .expect("the world has an output");
    NodeRef::Id(id)
}

fn plug(node: NodeRef, port: &str) -> Plug {
    Plug {
        node,
        port: port.to_owned(),
    }
}

#[test]
fn graph_edits_apply_whole_or_not_at_all() {
    let library = shared_library();
    let mut look = Look::default();
    let key = NodeRef::Named("key".into());
    let world_output = output(&look);
    let mut names = NodeNames::default();
    let added = apply_graph_edits(
        &mut look,
        library,
        &GraphEdits {
            graph: GraphRef::World,
            ops: vec![
                GraphOp::Add {
                    name: Some("key".into()),
                    kind: NodeKind::Extern("world.light".into()),
                    at: None,
                    values: vec![("azimuth".into(), Given::Numbers(vec![90.0]))],
                },
                GraphOp::Connect {
                    from: plug(key.clone(), "light"),
                    to: plug(world_output, "lights"),
                },
            ],
        },
        &mut names,
    )
    .expect("the light wires in");
    let (_, id) = added[0];
    let azimuth = look
        .world
        .body()
        .node(id)
        .and_then(|node| node.inputs.get("azimuth"))
        .and_then(|value| value.number())
        .expect("the azimuth is set");
    assert!(
        (azimuth.component(0) - 90f32.to_radians()).abs() < 1e-5,
        "degrees become radians"
    );

    let before = look.clone();
    let refused = apply_graph_edits(
        &mut look,
        library,
        &GraphEdits {
            graph: GraphRef::World,
            ops: vec![
                GraphOp::Set {
                    to: plug(NodeRef::Id(id), "intensity"),
                    value: Given::Numbers(vec![2.0]),
                },
                GraphOp::Set {
                    to: plug(NodeRef::Id(id), "wattage"),
                    value: Given::Numbers(vec![1.0]),
                },
            ],
        },
        &mut names,
    )
    .expect_err("there is no wattage");
    assert!(refused.to_string().starts_with("edit 2"), "{refused}");
    assert_eq!(look, before);

    let keys = |node: &str| LookKeys {
        set: vec![KeySet {
            target: KeyTarget::Socket {
                graph: GraphRef::World,
                node: NodeRef::Named(node.into()),
                port: "intensity".into(),
            },
            frame: 12,
            value: Some(Given::Numbers(vec![3.0])),
            curve: None,
        }],
        remove: Vec::new(),
    };
    apply_keys(
        &mut look,
        library,
        &[],
        &names,
        &keys("key"),
        VmdCurve::LINEAR,
    )
    .expect("a node keeps its name through the call");
    assert_eq!(look.last_frame(), 12);
    apply_keys(
        &mut look,
        library,
        &[],
        &names,
        &keys("rim"),
        VmdCurve::LINEAR,
    )
    .expect_err("no node is called rim");
}
