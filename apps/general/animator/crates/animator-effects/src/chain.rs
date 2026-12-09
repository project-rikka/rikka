use std::collections::{BTreeMap, BTreeSet};

use rikka_shader_graph::{Behavior, Body, Graph, GraphKind, Library, NodeId, NodeKind, PortRef};
use rikka_shader_presets::layers::Bundle;

use crate::build::IMAGE;
use crate::recipe::Section;
use crate::stack::recipe_of;

const COMPOSITE_PORTS: &[&str] = &[IMAGE];

pub(crate) fn chain_ports(kind: GraphKind) -> &'static [&'static str] {
    static MATERIAL: std::sync::OnceLock<[&'static str; 4]> = std::sync::OnceLock::new();
    match kind {
        GraphKind::Composite => COMPOSITE_PORTS,
        GraphKind::Material => MATERIAL.get_or_init(Bundle::names),
        GraphKind::World => &[],
    }
}

pub(crate) fn is_link(graph: &Graph, library: &Library, node: NodeId) -> bool {
    let Some(primary) = chain_ports(graph.kind()).first() else {
        return false;
    };
    let Some(held) = graph.body().node(node) else {
        return false;
    };
    match &held.kind {
        NodeKind::Call(name) => graph.function(name).is_some_and(|function| {
            function.inputs.iter().any(|port| port.name == *primary)
                && function.outputs.iter().any(|port| port.name == *primary)
        }),
        NodeKind::Extern(id) => library.get(id).is_some_and(|spec| {
            matches!(spec.behavior, Behavior::Filter)
                && spec.inputs.iter().any(|port| port.name == *primary)
                && spec.outputs.iter().any(|port| port.name == *primary)
        }),
        _ => false,
    }
}

#[derive(Clone, Debug)]
pub(crate) struct Chain {
    pub(crate) ports: &'static [&'static str],
    pub(crate) output: NodeId,
    pub(crate) root: Option<NodeId>,
    pub(crate) sequence: Vec<(NodeId, bool)>,
}

fn hang(
    hanging: &BTreeMap<Option<NodeId>, Vec<NodeId>>,
    parent: Option<NodeId>,
    placed: &mut BTreeSet<NodeId>,
    sequence: &mut Vec<(NodeId, bool)>,
) {
    let Some(children) = hanging.get(&parent) else {
        return;
    };
    for child in children {
        if placed.insert(*child) {
            sequence.push((*child, false));
            hang(hanging, Some(*child), placed, sequence);
        }
    }
}

fn source(body: &Body, node: NodeId, port: &str) -> Option<PortRef> {
    body.source(&PortRef::new(node, port)).cloned()
}

impl Chain {
    pub(crate) fn read(graph: &Graph, library: &Library) -> Option<Self> {
        let ports = chain_ports(graph.kind());
        let primary = *ports.first()?;
        let body = graph.body();
        let output = body.output()?;
        let mut path = Vec::new();
        let mut at = source(body, output, primary);
        while let Some(from) = at.take() {
            if from.port != primary
                || path.contains(&from.node)
                || !is_link(graph, library, from.node)
            {
                at = Some(from);
                break;
            }
            path.push(from.node);
            at = source(body, from.node, primary);
        }
        path.reverse();
        let root = at.map(|from| from.node);
        let on: BTreeSet<NodeId> = path.iter().copied().collect();
        let mut hanging: BTreeMap<Option<NodeId>, Vec<NodeId>> = BTreeMap::new();
        for id in body.nodes().keys() {
            if on.contains(id) || !is_link(graph, library, *id) {
                continue;
            }
            let parent = source(body, *id, primary).map(|from| from.node);
            hanging.entry(parent).or_default().push(*id);
        }
        let mut sequence = Vec::new();
        let mut placed = BTreeSet::new();
        hang(&hanging, None, &mut placed, &mut sequence);
        if root.is_some() {
            hang(&hanging, root, &mut placed, &mut sequence);
        }
        for node in &path {
            sequence.push((*node, true));
            hang(&hanging, Some(*node), &mut placed, &mut sequence);
        }
        let leftover = hanging.values().flatten().copied();
        let leftover: Vec<NodeId> = leftover.filter(|node| placed.insert(*node)).collect();
        sequence.extend(leftover.into_iter().map(|node| (node, false)));
        Some(Self {
            ports,
            output,
            root,
            sequence,
        })
    }

    pub(crate) fn display_start(&self, graph: &Graph) -> usize {
        self.sequence
            .iter()
            .position(|(node, on)| {
                *on && recipe_of(graph, *node)
                    .0
                    .is_some_and(|recipe| recipe.section == Section::Tone)
            })
            .unwrap_or(self.sequence.len())
    }

    pub(crate) fn index(&self, node: NodeId) -> Option<usize> {
        self.sequence.iter().position(|(held, _)| *held == node)
    }

    pub(crate) fn is_on(&self, node: NodeId) -> bool {
        self.sequence.iter().any(|(held, on)| *held == node && *on)
    }

    pub(crate) fn before(&self, index: usize) -> Option<NodeId> {
        self.sequence[..index.min(self.sequence.len())]
            .iter()
            .rev()
            .find(|(_, on)| *on)
            .map(|(node, _)| *node)
    }

    pub(crate) fn after(&self, index: usize) -> NodeId {
        self.sequence
            .iter()
            .skip(index)
            .find(|(_, on)| *on)
            .map_or(self.output, |(node, _)| *node)
    }

    pub(crate) fn feeding(
        &self,
        body: &Body,
        index: usize,
    ) -> Vec<(&'static str, Option<PortRef>)> {
        match self.before(index) {
            Some(node) => self
                .ports
                .iter()
                .map(|port| (*port, Some(PortRef::new(node, *port))))
                .collect(),
            None => {
                let first = self.after(0);
                self.ports
                    .iter()
                    .map(|port| (*port, source(body, first, port)))
                    .collect()
            }
        }
    }
}
