use std::collections::BTreeSet;

use rikka_shader_graph::{
    Edit, Graph, GraphKind, Library, NodeId, NodeKind, ParameterDecl, PortRef, PortSpec, Scope,
};
use rikka_slang::{Hint as SchemaHint, Literal, ParameterKind};

use crate::build::{PRESENCE, scratch};
use crate::chain::{Chain, chain_ports};
use crate::error::{Error, Result};
use crate::recipe::{Recipe, Section};
use crate::stack::{Stack, presence_of};

const STEP: [f32; 2] = [-240.0, 160.0];

fn chain(graph: &Graph, library: &Library) -> Result<Chain> {
    Chain::read(graph, library).ok_or(Error::NoOutput)
}

fn output(graph: &Graph) -> Result<NodeId> {
    graph.body().output().ok_or(Error::NoOutput)
}

fn spot(graph: &Graph, near: NodeId) -> [f32; 2] {
    let at = graph
        .body()
        .node(near)
        .map_or([0.0, 0.0], |node| node.position);
    [at[0] + STEP[0], at[1] + STEP[1]]
}

fn add_node(graph: &mut Graph, library: &Library, kind: NodeKind, near: NodeId) -> Result<NodeId> {
    let position = spot(graph, near);
    Ok(graph
        .edit(library, Scope::Main)
        .add_node(kind, position)?
        .value)
}

fn connect(graph: &mut Graph, library: &Library, from: PortRef, to: PortRef) -> Result<()> {
    graph.edit(library, Scope::Main).connect(from, to)?;
    Ok(())
}

fn disconnect(graph: &mut Graph, library: &Library, to: PortRef) -> Result<()> {
    graph.edit(library, Scope::Main).disconnect(to)?;
    Ok(())
}

fn feed(graph: &mut Graph, library: &Library, from: Option<PortRef>, to: PortRef) -> Result<()> {
    match from {
        Some(from) => connect(graph, library, from, to),
        None => disconnect(graph, library, to),
    }
}

fn source(graph: &Graph, node: NodeId, port: &str) -> Option<PortRef> {
    graph.body().source(&PortRef::new(node, port)).cloned()
}

fn place(graph: &mut Graph, library: &Library, node: NodeId, index: usize, on: bool) -> Result<()> {
    let mut chain = chain(graph, library)?;
    chain.sequence.retain(|(held, _)| *held != node);
    let feeding = chain.feeding(graph.body(), index);
    let successor = chain.after(index);
    for (port, from) in feeding {
        feed(graph, library, from, PortRef::new(node, port))?;
    }
    if on {
        for port in chain.ports {
            connect(
                graph,
                library,
                PortRef::new(node, *port),
                PortRef::new(successor, *port),
            )?;
        }
    }
    Ok(())
}

fn bypass(graph: &mut Graph, library: &Library, node: NodeId) -> Result<()> {
    let chain = chain(graph, library)?;
    let Some(index) = chain.index(node).filter(|_| chain.is_on(node)) else {
        return Ok(());
    };
    let successor = chain.after(index + 1);
    for port in chain.ports {
        let from = source(graph, node, port);
        feed(graph, library, from, PortRef::new(successor, *port))?;
    }
    Ok(())
}

fn rehang(graph: &mut Graph, library: &Library, node: NodeId) -> Result<()> {
    for port in chain_ports(graph.kind()) {
        let from = source(graph, node, port);
        let consumers: Vec<PortRef> = graph
            .body()
            .connections()
            .iter()
            .filter(|connection| connection.from.node == node && connection.from.port == *port)
            .map(|connection| connection.to.clone())
            .collect();
        for to in consumers {
            feed(graph, library, from.clone(), to)?;
        }
    }
    Ok(())
}

fn section_end(graph: &Graph, chain: &Chain, section: Section) -> usize {
    match section {
        Section::Scene | Section::Tone => chain.display_start(graph),
        _ => chain.sequence.len(),
    }
}

fn prune_functions(graph: &mut Graph, library: &Library, dropped: &str) -> Result<()> {
    let mut candidates = BTreeSet::new();
    let mut open = vec![dropped.to_owned()];
    while let Some(name) = open.pop() {
        if let Some(function) = graph.function(&name)
            && candidates.insert(name)
        {
            open.extend(function.calls().map(str::to_owned));
        }
    }
    let mut kept: BTreeSet<String> = BTreeSet::new();
    let mut open: Vec<String> = graph
        .scopes()
        .filter(|(scope, _)| match scope {
            Scope::Main => true,
            Scope::Function(name) => !candidates.contains(name),
        })
        .flat_map(|(_, body)| body.nodes().values())
        .filter_map(|node| match &node.kind {
            NodeKind::Call(name) => Some(name.clone()),
            _ => None,
        })
        .collect();
    while let Some(name) = open.pop() {
        if let Some(function) = graph.function(&name)
            && kept.insert(name)
        {
            open.extend(function.calls().map(str::to_owned));
        }
    }
    let removed = candidates
        .difference(&kept)
        .map(|name| Edit::RemoveFunction { name: name.clone() })
        .collect();
    graph.apply(library, Edit::Batch(removed))?;
    Ok(())
}

fn world_port(port: &str) -> Option<PortSpec> {
    animator_look::world_outputs()
        .into_iter()
        .find(|spec| spec.name == port)
}

fn attach(graph: &mut Graph, library: &Library, node: NodeId, port: &'static str) -> Result<()> {
    let output = output(graph)?;
    let from = match graph.body().node(node).map(|held| &held.kind) {
        Some(NodeKind::Extern(id)) => library
            .get(id)
            .and_then(|spec| spec.outputs.first())
            .map(|out| out.name),
        _ => None,
    }
    .ok_or(Error::NoCard(node))?;
    let to = PortRef::new(output, port);
    if !world_port(port).is_some_and(|spec| spec.many) {
        disconnect(graph, library, to.clone())?;
    }
    connect(graph, library, PortRef::new(node, from), to)
}

fn detach_record(graph: &mut Graph, library: &Library, node: NodeId) -> Result<()> {
    let attached: Vec<(PortRef, PortRef)> = graph
        .body()
        .connections()
        .iter()
        .filter(|connection| connection.from.node == node)
        .map(|connection| (connection.from.clone(), connection.to.clone()))
        .collect();
    for (from, to) in attached {
        graph.edit(library, Scope::Main).detach(from, to)?;
    }
    Ok(())
}

pub fn add(graph: &mut Graph, library: &Library, recipe: &Recipe) -> Result<NodeId> {
    if recipe.graph() != graph.kind() {
        return Err(Error::WrongGraph(recipe.id, recipe.graph().name()));
    }
    let output = output(graph)?;
    match recipe.section {
        Section::Port(port) => {
            let id = recipe.node().ok_or(Error::Base(recipe.id))?;
            let node = add_node(graph, library, NodeKind::Extern(id.to_owned()), output)?;
            attach(graph, library, node, port)?;
            Ok(node)
        }
        Section::Base => Err(Error::Base(recipe.id)),
        Section::Scene | Section::Tone | Section::Display | Section::Layer => {
            let built = scratch(library, recipe)?.ok_or(Error::Base(recipe.id))?;
            let function = graph.absorb(library, &built.graph, &built.function)?.value;
            let chain = chain(graph, library)?;
            let index = section_end(graph, &chain, recipe.section);
            let near = chain.after(index);
            let node = add_node(graph, library, NodeKind::Call(function), near)?;
            place(graph, library, node, index, true)?;
            Ok(node)
        }
    }
}

pub fn set_on(graph: &mut Graph, library: &Library, node: NodeId, on: bool) -> Result<()> {
    if graph.kind() == GraphKind::World {
        let stack = Stack::read(graph, library);
        let card = stack.card(node).ok_or(Error::NoCard(node))?;
        let Section::Port(port) = card.section else {
            return Ok(());
        };
        return match (card.on, on) {
            (false, true) => attach(graph, library, node, port),
            (true, false) => detach_record(graph, library, node),
            _ => Ok(()),
        };
    }
    let chain = chain(graph, library)?;
    let index = chain.index(node).ok_or(Error::NoCard(node))?;
    match (chain.is_on(node), on) {
        (false, true) => place(graph, library, node, index, true),
        (true, false) => bypass(graph, library, node),
        _ => Ok(()),
    }
}

pub fn remove(graph: &mut Graph, library: &Library, node: NodeId) -> Result<()> {
    let presence = presence_of(graph, node);
    let called = match graph.body().node(node).map(|held| &held.kind) {
        Some(NodeKind::Call(name)) => Some(name.clone()),
        _ => None,
    };
    if graph.kind() != GraphKind::World {
        bypass(graph, library, node)?;
        rehang(graph, library, node)?;
    }
    graph.edit(library, Scope::Main).remove_node(node)?;
    if let Some(name) = called {
        prune_functions(graph, library, &name)?;
    }
    if let Some(parameter) = presence {
        forget_parameter(graph, library, &parameter)?;
    }
    Ok(())
}

pub fn move_before(
    graph: &mut Graph,
    library: &Library,
    node: NodeId,
    before: Option<NodeId>,
) -> Result<()> {
    if graph.kind() == GraphKind::World || before == Some(node) {
        return Ok(());
    }
    let stack = Stack::read(graph, library);
    let card = stack.card(node).ok_or(Error::NoCard(node))?;
    let (on, section) = (card.on, card.section);
    bypass(graph, library, node)?;
    rehang(graph, library, node)?;
    let mut chain = chain(graph, library)?;
    chain.sequence.retain(|(held, _)| *held != node);
    let index = match before.and_then(|before| chain.index(before)) {
        Some(index) => index,
        None => section_end(graph, &chain, section),
    };
    place(graph, library, node, index, on)
}

pub fn duplicate(graph: &mut Graph, library: &Library, node: NodeId) -> Result<NodeId> {
    let held = graph
        .body()
        .node(node)
        .cloned()
        .ok_or(Error::NoCard(node))?;
    let card = Stack::read(graph, library)
        .card(node)
        .cloned()
        .ok_or(Error::NoCard(node))?;
    let after = match card.section {
        Section::Port(_) => 0,
        _ => {
            let chain = chain(graph, library)?;
            chain
                .index(node)
                .map_or(chain.sequence.len(), |index| index + 1)
        }
    };
    let position = [held.position[0], held.position[1] + STEP[1]];
    let copy = graph
        .edit(library, Scope::Main)
        .add_node(held.kind.clone(), position)?
        .value;
    for (port, value) in &held.inputs {
        graph
            .edit(library, Scope::Main)
            .set_input(copy, port, Some(value.clone()))?;
    }
    let chained = chain_ports(graph.kind());
    let linked: Vec<(PortRef, String)> = graph
        .body()
        .connections()
        .iter()
        .filter(|connection| {
            connection.to.node == node && !chained.contains(&connection.to.port.as_str())
        })
        .map(|connection| (connection.from.clone(), connection.to.port.clone()))
        .collect();
    for (from, port) in linked {
        connect(graph, library, from, PortRef::new(copy, port))?;
    }
    match card.section {
        Section::Port(port) => {
            if card.on && world_port(port).is_some_and(|spec| spec.many) {
                attach(graph, library, copy, port)?;
            }
        }
        _ => place(graph, library, copy, after, card.on)?,
    }
    Ok(copy)
}

fn forget_parameter(graph: &mut Graph, library: &Library, parameter: &str) -> Result<()> {
    let readers: Vec<NodeId> = graph
        .body()
        .nodes()
        .iter()
        .filter(|(_, held)| matches!(&held.kind, NodeKind::Parameter(name) if name == parameter))
        .map(|(id, _)| *id)
        .collect();
    let used = readers.iter().any(|reader| {
        graph
            .body()
            .connections()
            .iter()
            .any(|connection| connection.from.node == *reader)
    });
    if used {
        return Ok(());
    }
    for reader in readers {
        graph.edit(library, Scope::Main).remove_node(reader)?;
    }
    if graph.parameter(parameter).is_some() {
        graph.remove_parameter(library, parameter)?;
    }
    Ok(())
}

pub fn presence(graph: &mut Graph, library: &Library, node: NodeId) -> Result<String> {
    if let Some(found) = presence_of(graph, node) {
        return Ok(found);
    }
    if graph.body().node(node).is_none() {
        return Err(Error::NoCard(node));
    }
    let name = (0..)
        .map(|number| format!("{PRESENCE}_{}_{number}", node.get()))
        .find(|candidate| graph.parameter(candidate).is_none())
        .expect("some numbered name is free");
    let parameter = ParameterDecl::new(name.clone(), ParameterKind::Bool)
        .with_default(Literal::Bool(true))
        .with_hint(SchemaHint::Hidden);
    graph.add_parameter(library, parameter)?;
    let reader = add_node(graph, library, NodeKind::Parameter(name.clone()), node)?;
    connect(
        graph,
        library,
        PortRef::new(reader, "value"),
        PortRef::new(node, PRESENCE),
    )?;
    Ok(name)
}
