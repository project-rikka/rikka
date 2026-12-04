use std::collections::HashSet;

use rikka_model_core::{Animation, Error, Model, NodeId, Requirement, Result, Track};

use crate::NAME;

const STILL: f32 = 1e-5;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Layout {
    EndSite,
    Rotation,
    Placement,
}

#[derive(Clone, Debug)]
pub(super) struct Joint {
    pub node: NodeId,
    pub name: String,
    pub children: Vec<usize>,
    pub layout: Layout,
}

#[derive(Clone, Debug)]
pub(super) struct Skeleton {
    pub joints: Vec<Joint>,
    pub roots: Vec<usize>,
}

impl Skeleton {
    pub(super) fn select(model: &Model, animation: Option<&Animation>) -> Result<Self> {
        let chosen = chosen(model);
        let mut slots: Vec<Option<usize>> = vec![None; model.nodes.len()];
        let mut order = Vec::new();
        model.visit(|node| {
            if chosen[node.index()] {
                slots[node.index()] = Some(order.len());
                order.push(node);
            }
        });
        if order.is_empty() {
            return Err(Error::Unmet {
                format: NAME,
                requirement: Requirement::Skeleton,
            });
        }

        let mut animated = vec![false; model.nodes.len()];
        let mut moved = vec![false; model.nodes.len()];
        for channel in animation.iter().flat_map(|animation| &animation.channels) {
            let rest = model.node(channel.target).transform.translation;
            match &channel.track {
                Track::Rotation(curve) if !curve.times.is_empty() => {
                    animated[channel.target.index()] = true;
                }
                Track::Translation(curve) if !curve.times.is_empty() => {
                    animated[channel.target.index()] = true;
                    if curve
                        .values
                        .iter()
                        .any(|value| (*value - rest).length() > STILL * (1.0 + rest.length()))
                    {
                        moved[channel.target.index()] = true;
                    }
                }
                _ => {}
            }
        }

        let mut names = Names::default();
        let mut joints = Vec::with_capacity(order.len());
        let mut roots = Vec::new();
        for (slot, &node) in order.iter().enumerate() {
            let described = model.node(node);
            let children: Vec<usize> = described
                .children
                .iter()
                .filter_map(|child| slots[child.index()])
                .collect();
            let root = described.parent.is_none();
            if root {
                roots.push(slot);
            }
            let layout = match (root, children.is_empty(), animated[node.index()]) {
                (true, _, _) => Layout::Placement,
                (false, true, false) => Layout::EndSite,
                _ if moved[node.index()] => Layout::Placement,
                _ => Layout::Rotation,
            };
            let name = match layout {
                Layout::EndSite => String::new(),
                _ => names.claim(&described.name, slot),
            };
            joints.push(Joint {
                node,
                name,
                children,
                layout,
            });
        }
        Ok(Self { joints, roots })
    }
}

fn chosen(model: &Model) -> Vec<bool> {
    let mut chosen = vec![false; model.nodes.len()];
    match model.skins.is_empty() {
        true => {
            for (slot, node) in model.nodes.iter().enumerate() {
                chosen[slot] = node.mesh.is_none() && node.camera.is_none() && node.light.is_none();
            }
        }
        false => {
            for joint in model.skins.iter().flat_map(|skin| &skin.joints) {
                chosen[joint.index()] = true;
            }
        }
    }
    for slot in 0..chosen.len() {
        if !chosen[slot] {
            continue;
        }
        let mut above = model.nodes[slot].parent;
        while let Some(node) = above.filter(|node| !chosen[node.index()]) {
            chosen[node.index()] = true;
            above = model.node(node).parent;
        }
    }
    chosen
}

#[derive(Default)]
struct Names {
    taken: HashSet<String>,
}

impl Names {
    fn claim(&mut self, name: &str, slot: usize) -> String {
        let cleaned: String = name
            .chars()
            .map(
                |character| match character.is_whitespace() || matches!(character, '{' | '}') {
                    true => '_',
                    false => character,
                },
            )
            .collect();
        let base = match cleaned.is_empty() {
            true => format!("joint{slot}"),
            false => cleaned,
        };
        let mut candidate = base.clone();
        let mut suffix = 2;
        while !self.taken.insert(candidate.clone()) {
            candidate = format!("{base}_{suffix}");
            suffix += 1;
        }
        candidate
    }
}
