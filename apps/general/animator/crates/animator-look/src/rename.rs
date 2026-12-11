use std::sync::Arc;

use rikka_shader_graph::{Edit, Graph, Hint, Library, SocketRef, SocketValue};

use crate::asset::Asset;
use crate::error::Error;
use crate::graph_ref::GraphRef;
use crate::keys::{KeyEdit, LookKey, SlotKey, Target};
use crate::look::{Look, port_hint};
use crate::name::Name;
use crate::slots::SlotEdit;
use crate::value::LookValue;

const UNNAMING_PORTS: &[&str] = &["bone", "parameter"];

fn renamed(text: &str, from: &str, to: &str) -> Option<String> {
    let names: Vec<&str> = text.split(',').map(str::trim).collect();
    names.contains(&from).then(|| {
        names
            .iter()
            .map(|name| if *name == from { to } else { name })
            .collect::<Vec<_>>()
            .join(", ")
    })
}

fn names_subjects(graph: &Graph, library: &Library, socket: &SocketRef) -> bool {
    !UNNAMING_PORTS.contains(&socket.port.as_str())
        && port_hint(graph, library, socket) == Some(Hint::Text)
}

fn rename_in_graph(
    graph: &mut Arc<Graph>,
    library: &Library,
    from: &str,
    to: &str,
) -> Result<bool, rikka_shader_graph::GraphError> {
    let mut edits = Vec::new();
    for (scope, body) in graph.scopes() {
        for (id, node) in body.nodes() {
            for (port, value) in &node.inputs {
                let SocketValue::Asset(text) = value else {
                    continue;
                };
                let socket = SocketRef::new(scope.clone(), *id, port.clone());
                if !names_subjects(graph, library, &socket) {
                    continue;
                }
                if let Some(text) = renamed(text, from, to) {
                    edits.push(Edit::SetInput {
                        scope: scope.clone(),
                        id: *id,
                        port: port.clone(),
                        value: Some(SocketValue::Asset(text)),
                    });
                }
            }
        }
    }
    if edits.is_empty() {
        return Ok(false);
    }
    Arc::make_mut(graph).apply(library, Edit::Batch(edits))?;
    Ok(true)
}

impl Look {
    pub fn rename_subject(
        &mut self,
        library: &Library,
        from: &str,
        to: &str,
    ) -> Result<bool, Error> {
        if from == to {
            return Ok(false);
        }
        let mut changed = false;
        let graphs: Vec<GraphRef> = self.graphs().map(|(graph, _)| graph).collect();
        for graph in &graphs {
            let held = self.graph_mut(graph)?;
            changed |= rename_in_graph(held, library, from, to).map_err(|source| Error::Edit {
                graph: graph.clone(),
                source: Box::new(source),
            })?;
        }
        let (old, new) = (Name::new(from), Name::new(to));
        let moved: Vec<SlotEdit> = self
            .slots
            .figure(old)
            .flat_map(|(material, slot)| {
                [
                    SlotEdit::Replace {
                        figure: old,
                        material,
                        slot: None,
                    },
                    SlotEdit::Replace {
                        figure: new,
                        material,
                        slot: Some(slot.clone()),
                    },
                ]
            })
            .collect();
        changed |= !moved.is_empty();
        self.slots.apply(SlotEdit::Batch(moved));
        let mut keys = KeyEdit::default();
        for key in self.keys.tracks().all_keys() {
            let mapped = match (&key.target, &key.value) {
                (Target::Slot(slot), _) if slot.figure == old => LookKey {
                    target: Target::Slot(SlotKey {
                        figure: new,
                        ..*slot
                    }),
                    ..key.clone()
                },
                (Target::Socket(socket), LookValue::Asset(text)) => {
                    let names = self
                        .graph(&socket.graph)
                        .is_some_and(|graph| names_subjects(graph, library, &socket.socket));
                    let Some(text) = renamed(text, from, to).filter(|_| names) else {
                        continue;
                    };
                    LookKey {
                        value: LookValue::Asset(Asset::new(&text)),
                        ..key.clone()
                    }
                }
                _ => continue,
            };
            keys.removed.push(key.clone());
            keys.added.push(mapped);
        }
        changed |= !keys.removed.is_empty();
        self.keys.apply(keys);
        Ok(changed)
    }
}
