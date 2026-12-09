use animator_shader::empty_material;
use animator_shader_editor::{CatalogLine, Dragged, catalog_lines};
use rikka_shader_graph::{Category, Entry, NodeKind, Op, Scope, ValueType};

use crate::support::library;

fn entries(lines: &[CatalogLine]) -> Vec<&Entry> {
    lines
        .iter()
        .filter_map(|line| match line {
            CatalogLine::Entry(entry) => Some(entry),
            CatalogLine::Heading(_) => None,
        })
        .collect()
}

#[test]
fn a_dropped_link_keeps_only_nodes_that_can_take_it() {
    let library = library();
    let graph = empty_material(&library).unwrap();
    let catalog = graph.catalog(&library, &Scope::Main);

    let shaders = catalog_lines(
        catalog.clone(),
        "",
        Some(Dragged::FromOutput(Some(ValueType::Shader))),
    );
    let kept = entries(&shaders);
    assert!(kept.iter().any(|entry| entry.kind == NodeKind::MixShader));
    assert!(
        kept.iter()
            .all(|entry| !matches!(entry.kind, NodeKind::Op(_)))
    );

    let colours = catalog_lines(
        catalog,
        "",
        Some(Dragged::FromInput(Some(ValueType::Float3))),
    );
    let kept = entries(&colours);
    assert!(
        kept.iter()
            .any(|entry| entry.kind == NodeKind::Op(Op::Multiply))
    );
    assert!(kept.iter().all(|entry| entry.kind != NodeKind::Output));
    assert!(kept.iter().all(|entry| {
        entry.category != Category::Shader
            || entry
                .ports
                .outputs
                .iter()
                .any(|port| port.ty != rikka_shader_graph::PortType::Value(ValueType::Shader))
    }));
}
