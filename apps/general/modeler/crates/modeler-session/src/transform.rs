use glam::{Quat, Vec3};
use rikka_mesh_build::{Falloff, falloff_weights};
use rikka_mesh_edit::{EditMesh, VertId};
use rikka_spatial::PointTree;

const PAIRED: f32 = 1e-4;

/// How far around the picked points others follow.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Reach {
    pub radius: f32,
    pub falloff: Falloff,
    /// Measures along the edges instead of through space.
    pub connected: bool,
}

/// Moves, turns and scales the picked points around a pivot.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Transform {
    pub shift: Vec3,
    pub turn: Quat,
    pub scale: Vec3,
    pub pivot: Vec3,
    pub reach: Option<Reach>,
    /// Points across the middle of the figure move along.
    pub mirror: bool,
}

impl Transform {
    /// Leaves everything where it is.
    #[must_use]
    pub fn around(pivot: Vec3) -> Transform {
        Transform {
            shift: Vec3::ZERO,
            turn: Quat::IDENTITY,
            scale: Vec3::ONE,
            pivot,
            reach: None,
            mirror: false,
        }
    }

    fn moved(&self, at: Vec3) -> Vec3 {
        self.turn * ((at - self.pivot) * self.scale) + self.pivot + self.shift
    }
}

fn weights(mesh: &EditMesh, picked: &[bool], reach: Option<Reach>) -> Vec<f32> {
    let full = |picked: &bool| if *picked { 1.0 } else { 0.0 };
    match reach {
        None => picked.iter().map(full).collect(),
        Some(reach) if reach.connected => {
            falloff_weights(&mesh.to_polymesh(), picked, reach.radius, reach.falloff)
        }
        Some(reach) => {
            let held = mesh.positions().iter().zip(picked);
            let tree = PointTree::new(held.filter(|(_, picked)| **picked).map(|(at, _)| *at));
            let weight = |(at, picked): (&Vec3, &bool)| match picked {
                true => 1.0,
                false => tree
                    .nearest(*at)
                    .filter(|near| near.distance < reach.radius)
                    .map_or(0.0, |near| reach.falloff.at(near.distance / reach.radius)),
            };
            mesh.positions().iter().zip(picked).map(weight).collect()
        }
    }
}

/// Applies a transform to the picked points. Point ids have to be their places in the mesh.
pub(crate) fn apply(mesh: &mut EditMesh, transform: &Transform) {
    let picked: Vec<bool> = mesh
        .verts()
        .map(|vert| mesh.is_vert_selected(vert) && !mesh.is_vert_hidden(vert))
        .collect();
    let mut weights = weights(mesh, &picked, transform.reach);
    for vert in mesh.verts() {
        if mesh.is_vert_hidden(vert) {
            weights[vert.index()] = 0.0;
        }
    }
    let before = mesh.positions().to_vec();
    let mut after: Vec<Vec3> = before
        .iter()
        .zip(&weights)
        .map(|(&at, &weight)| match weight {
            0.0 => at,
            1.0 => transform.moved(at),
            weight => at.lerp(transform.moved(at), weight),
        })
        .collect();
    if transform.mirror {
        mirror(&before, &weights, &mut after);
    }
    let moved: Vec<VertId> = mesh
        .verts()
        .filter(|vert| before[vert.index()] != after[vert.index()])
        .collect();
    for &vert in &moved {
        mesh.set_position(vert, after[vert.index()]);
    }
    mesh.update_normals_around(moved);
}

/// Gives every point the mirrored move of its partner when that one moves more.
fn mirror(before: &[Vec3], weights: &[f32], after: &mut [Vec3]) {
    let across = Vec3::new(-1.0, 1.0, 1.0);
    let tree = PointTree::new(before.iter().copied());
    let moved = after.to_vec();
    for (point, at) in before.iter().enumerate() {
        if at.x.abs() <= PAIRED {
            after[point].x = at.x;
            continue;
        }
        let partner = tree.nearest(*at * across);
        if let Some(partner) = partner.filter(|partner| partner.distance <= PAIRED) {
            let partner = partner.index as usize;
            if weights[partner] > weights[point] {
                after[point] = *at + (moved[partner] - before[partner]) * across;
            }
        }
    }
}
