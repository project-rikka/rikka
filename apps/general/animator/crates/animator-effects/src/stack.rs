use std::collections::{BTreeMap, BTreeSet};

use rikka_shader_graph::{Graph, GraphKind, Library, NodeId, NodeKind, PortRef};

use crate::build::PRESENCE;
use crate::chain::Chain;
use crate::recipe::{Recipe, Section, of_node, recipe};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Form {
    Wrapped,
    Bare,
    Custom,
}

#[derive(Clone, Debug)]
pub struct Card {
    pub node: NodeId,
    pub recipe: Option<&'static Recipe>,
    pub on: bool,
    pub section: Section,
    pub form: Form,
    pub presence: Option<String>,
}

impl Card {
    pub fn id(&self) -> Option<&'static str> {
        self.recipe.map(|recipe| recipe.id)
    }

    pub fn is_movable(&self) -> bool {
        !matches!(
            self.section,
            Section::Base | Section::Tone | Section::Port(_)
        )
    }
}

#[derive(Clone, Debug)]
pub struct Stack {
    pub kind: GraphKind,
    pub cards: Vec<Card>,
}

pub(crate) fn recipe_of(graph: &Graph, node: NodeId) -> (Option<&'static Recipe>, Form) {
    let Some(held) = graph.body().node(node) else {
        return (None, Form::Custom);
    };
    match &held.kind {
        NodeKind::Call(name) => {
            let found = graph
                .function(name)
                .and_then(|function| function.origin.as_deref())
                .and_then(|origin| recipe(graph.kind(), origin));
            match found {
                Some(found) => (Some(found), Form::Wrapped),
                None => (None, Form::Custom),
            }
        }
        NodeKind::Extern(id) => match of_node(id) {
            Some(found) => (Some(found), Form::Bare),
            None => (None, Form::Custom),
        },
        _ => (None, Form::Custom),
    }
}

pub(crate) fn presence_of(graph: &Graph, node: NodeId) -> Option<String> {
    let body = graph.body();
    let to = PortRef::new(node, PRESENCE);
    let from = body.source(&to)?;
    match &body.node(from.node)?.kind {
        NodeKind::Parameter(name) => Some(name.clone()),
        _ => None,
    }
}

fn card(graph: &Graph, node: NodeId, on: bool, section: Section) -> Card {
    let (recipe, form) = recipe_of(graph, node);
    Card {
        node,
        recipe,
        on,
        section,
        form,
        presence: presence_of(graph, node),
    }
}

fn chained(graph: &Graph, library: &Library) -> Vec<Card> {
    let Some(chain) = Chain::read(graph, library) else {
        return Vec::new();
    };
    let mut cards = Vec::new();
    if let Some(root) = chain.root
        && !matches!(
            graph.body().node(root).map(|held| &held.kind),
            Some(NodeKind::Layer(_))
        )
    {
        cards.push(card(graph, root, true, Section::Base));
    }
    match graph.kind() {
        GraphKind::Material => {
            for (node, on) in &chain.sequence {
                cards.push(card(graph, *node, *on, Section::Layer));
            }
        }
        _ => {
            let mut toned = false;
            for (node, on) in &chain.sequence {
                let mut held = card(graph, *node, *on, Section::Scene);
                let tone = held
                    .recipe
                    .is_some_and(|recipe| recipe.section == Section::Tone);
                held.section = match (toned, tone && *on) {
                    (false, true) => {
                        toned = true;
                        Section::Tone
                    }
                    (true, _) => Section::Display,
                    (false, false) => Section::Scene,
                };
                cards.push(held);
            }
        }
    }
    cards
}

fn world(graph: &Graph) -> Vec<Card> {
    let body = graph.body();
    let Some(output) = body.output() else {
        return Vec::new();
    };
    let feeding: BTreeSet<NodeId> = body
        .connections()
        .iter()
        .map(|connection| connection.from.node)
        .collect();
    let mut spare: BTreeMap<&str, Vec<NodeId>> = BTreeMap::new();
    for (node, held) in body.nodes() {
        if feeding.contains(node) {
            continue;
        }
        if let NodeKind::Extern(id) = &held.kind
            && let Some(Section::Port(port)) = of_node(id).map(|found| found.section)
        {
            spare.entry(port).or_default().push(*node);
        }
    }
    let mut cards: Vec<Card> = Vec::new();
    for port in animator_look::world_outputs() {
        let section = Section::Port(port.name);
        for from in body.sources(&PortRef::new(output, port.name)) {
            cards.push(card(graph, from.node, true, section));
        }
        for node in spare.remove(port.name).unwrap_or_default() {
            cards.push(card(graph, node, false, section));
        }
    }
    cards
}

impl Stack {
    pub fn read(graph: &Graph, library: &Library) -> Self {
        let cards = match graph.kind() {
            GraphKind::World => world(graph),
            GraphKind::Composite | GraphKind::Material => chained(graph, library),
        };
        Self {
            kind: graph.kind(),
            cards,
        }
    }

    pub fn card(&self, node: NodeId) -> Option<&Card> {
        self.cards.iter().find(|card| card.node == node)
    }
}
