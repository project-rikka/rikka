use animator_look::{GraphRef, Look, LookEdit, LookKey, LookValue, SocketKey, Target};
use rikka_mmd::VmdCurve;
use rikka_shader_graph::{Edit, NodeKind, Scope, SocketRef};

use crate::support::library;

fn key(target: &Target, frame: u32, value: LookValue) -> LookKey {
    LookKey {
        target: target.clone(),
        frame,
        value,
        curve: VmdCurve::LINEAR,
    }
}

fn socket(graph: GraphRef, node: u32, port: &str) -> Target {
    Target::Socket(SocketKey::new(
        graph,
        SocketRef::new(Scope::Main, node_id(node), port),
    ))
}

fn node_id(id: u32) -> rikka_shader_graph::NodeId {
    serde_json::from_value(serde_json::json!(id)).expect("a node id")
}

fn backdrop_node(look: &Look) -> rikka_shader_graph::NodeId {
    look.world
        .body()
        .nodes()
        .iter()
        .find(|(_, node)| node.kind == NodeKind::Extern("world.backdrop".into()))
        .map(|(id, _)| *id)
        .expect("the default world has a backdrop")
}

#[test]
fn removing_a_node_drops_its_tracks_until_undone() {
    let library = library();
    let mut look = Look::default();
    let backdrop = backdrop_node(&look);
    let color = socket(GraphRef::World, backdrop.get(), "color");
    look.keys.apply(
        look.keys
            .inserting(key(&color, 4, LookValue::Vec3([1.0, 0.0, 0.0]))),
    );
    let before = look.clone();
    let undo = look
        .apply(
            library,
            LookEdit::Graph {
                graph: GraphRef::World,
                edit: Edit::RemoveNode {
                    scope: Scope::Main,
                    id: backdrop,
                },
            },
        )
        .expect("removes the node");
    assert!(look.keys.is_empty());
    look.apply(library, undo).expect("restores it");
    assert_eq!(look, before);
}
