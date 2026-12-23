use std::collections::BTreeMap;

use rikka_model_core::{Model, MorphTarget, NodeId, Repeats};
use rikka_rk3d::{Expression, Key, Owner, PartRef, Scope};

use super::Scene;
use super::vrm::included;

impl Scene<'_> {
    pub(super) fn add_expression_shapes(&mut self) -> BTreeMap<Key, Vec<(PartRef, u32)>> {
        let document = self.document;
        document
            .body
            .expressions
            .iter()
            .map(|expression| (expression.key.clone(), self.expression_shape(expression)))
            .collect()
    }

    fn expression_shape(&mut self, expression: &Expression) -> Vec<(PartRef, u32)> {
        let home = Scope::Owner(Owner::Body);
        let mut moved: BTreeMap<PartRef, BTreeMap<u32, f32>> = BTreeMap::new();
        for (held, share) in included(&self.document.body.expressions, expression) {
            for bind in &held.morphs {
                let morph = bind.morph.resolved(&home);
                let Scope::Part(part) = &morph.scope else {
                    continue;
                };
                let place = self
                    .shown
                    .get(part)
                    .and_then(|shown| shown.morphs.get(&morph.key));
                if let Some(&index) = place {
                    let sums = moved.entry(part.clone()).or_default();
                    *sums.entry(index).or_default() += share * bind.weight;
                }
            }
        }
        moved
            .into_iter()
            .filter_map(|(part, binds)| {
                let binds: Vec<(u32, f32)> = binds.into_iter().collect();
                let index = match binds[..] {
                    [(index, 1.0)] => index,
                    _ => self.add_shape(&part, &expression.name, &binds)?,
                };
                Some((part, index))
            })
            .collect()
    }

    fn add_shape(&mut self, part: &PartRef, name: &str, binds: &[(u32, f32)]) -> Option<u32> {
        let node = self.shown.get(part)?.node;
        add_shape(self.builder.model_mut(), node, name, binds)
    }
}

pub(super) fn add_shape(
    model: &mut Model,
    node: NodeId,
    name: &str,
    binds: &[(u32, f32)],
) -> Option<u32> {
    let mesh = model.nodes[node.index()].mesh?;
    let targets = &mut model.meshes[mesh.index()].morph_targets;
    let mut sum = MorphTarget::new(name);
    for &(index, weight) in binds {
        let target = targets.get(index as usize)?;
        for (at, &vertex) in target.vertices.iter().enumerate() {
            let normal = target.normals.get(at).copied().unwrap_or_default();
            sum.push(vertex, target.positions[at] * weight, Some(normal * weight));
        }
    }
    sum.merge(Repeats::Sum);
    targets.push(sum);
    let index = targets.len() - 1;
    let weights = &mut model.nodes[node.index()].morph_weights;
    if !weights.is_empty() {
        weights.resize(index + 1, 0.0);
    }
    Some(index as u32)
}
