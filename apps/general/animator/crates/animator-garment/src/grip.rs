use std::collections::BTreeMap;

use rikka_model_core::glam::Vec3;
use rikka_model_core::{Model, NodeId};
use rikka_physics_tailor::VertexKey;

use crate::drape::Grip;

const COLUMN: f32 = 0.015;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Hold {
    pub top: f32,
    pub centre: Vec3,
}

pub fn pins(rest: &Model, grip: Grip) -> Vec<VertexKey> {
    let Some(mesh) = rest.meshes.first() else {
        return Vec::new();
    };
    let half = grip.width * 0.5;
    let held = |at: Vec3| at.x.abs() <= half;
    let column = |at: Vec3| (at.x / COLUMN).floor() as i32;
    let mut drawn = vec![false; mesh.vertices.len()];
    for &vertex in &mesh.indices {
        if let Some(slot) = drawn.get_mut(vertex as usize) {
            *slot = true;
        }
    }
    let positions = &mesh.vertices.positions;
    let mut tops: BTreeMap<i32, f32> = BTreeMap::new();
    for (at, _) in positions
        .iter()
        .zip(&drawn)
        .filter(|(at, drawn)| **drawn && held(**at))
    {
        let top = tops.entry(column(*at)).or_insert(f32::MIN);
        *top = top.max(at.y);
    }
    positions
        .iter()
        .zip(&drawn)
        .enumerate()
        .filter(|(_, (at, drawn))| {
            **drawn
                && held(**at)
                && tops
                    .get(&column(**at))
                    .is_some_and(|top| at.y >= top - grip.depth)
        })
        .map(|(vertex, _)| VertexKey::new(NodeId(0), vertex as u32))
        .collect()
}

#[must_use]
pub fn hold(rest: &Model, pins: &[VertexKey]) -> Option<Hold> {
    let mesh = rest.meshes.first()?;
    let points: Vec<Vec3> = pins
        .iter()
        .filter_map(|key| mesh.vertices.positions.get(key.vertex as usize).copied())
        .collect();
    let top = points.iter().map(|at| at.y).reduce(f32::max)?;
    let sum: Vec3 = points.iter().copied().sum();
    Some(Hold {
        top,
        centre: sum / points.len() as f32,
    })
}
