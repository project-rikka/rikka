use animator_effects::{Card, Recipe, Section, Stack, recipe};
use animator_look::shared_library;
use rikka_shader_graph::{Graph, GraphKind, NodeId};

pub(crate) fn find(graph: GraphKind, id: &str) -> &'static Recipe {
    recipe(graph, id).unwrap_or_else(|| panic!("{id} is a {} recipe", graph.name()))
}

pub(crate) fn cards(graph: &Graph) -> Vec<Card> {
    Stack::read(graph, shared_library()).cards
}

pub(crate) fn listed(graph: &Graph) -> Vec<(String, bool, Section)> {
    cards(graph)
        .into_iter()
        .map(|card| {
            let name = card.id().map_or_else(|| "custom".to_owned(), str::to_owned);
            (name, card.on, card.section)
        })
        .collect()
}

pub(crate) fn node_of(graph: &Graph, id: &str) -> NodeId {
    cards(graph)
        .into_iter()
        .find(|card| card.id() == Some(id))
        .unwrap_or_else(|| panic!("a {id} card is in the stack"))
        .node
}

pub(crate) fn add(graph: &mut Graph, id: &str) -> NodeId {
    let recipe = find(graph.kind(), id);
    animator_effects::add(graph, shared_library(), recipe)
        .unwrap_or_else(|error| panic!("{id} is added: {error}"))
}

pub(crate) fn assert_valid(graph: &Graph) {
    let report = graph.validate(shared_library());
    assert!(
        report.is_valid(),
        "the graph validates: {:?}",
        report.errors()
    );
}
