use glam::{Mat4, Vec3};
use rikka_polymesh::{Influence, MergeData, Polymesh};
use rustc_hash::FxHashMap;

use crate::error::{Error, Result};
use crate::rework::{NewCorner, Rework};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum Axis {
    #[default]
    X,
    Y,
    Z,
}

impl Axis {
    #[must_use]
    pub fn index(self) -> usize {
        self as usize
    }

    #[must_use]
    pub fn mirror(self, mut position: Vec3) -> Vec3 {
        position[self.index()] = -position[self.index()];
        position
    }
}

/// The mesh on the other side of the axis plane. `partner` names the vertex group that takes
/// over from another, such as the right hand from the left.
#[must_use]
pub fn mirrored(mesh: &Polymesh, axis: Axis, partner: &dyn Fn(&str) -> Option<String>) -> Polymesh {
    let mut copy = mesh.clone();
    copy.clear_ids();
    copy.transform(&Mat4::from_scale(axis.mirror(Vec3::ONE)));
    let names: Vec<String> = copy
        .vertex_groups
        .groups
        .iter()
        .map(|group| group.name.clone())
        .collect();
    let targets: Vec<u32> = names
        .iter()
        .enumerate()
        .map(|(own, name)| {
            partner(name).map_or(own as u32, |other| {
                copy.vertex_groups
                    .index(&other)
                    .unwrap_or_else(|| copy.vertex_groups.add(other))
            })
        })
        .collect();
    copy.vertex_groups.weights.edit_rows(|_, row| {
        for influence in row.iter_mut() {
            *influence = Influence {
                group: targets[influence.group as usize],
                ..*influence
            };
        }
        row.sort_by_key(|influence| influence.group);
    });
    copy
}

/// Keeps one side of the axis plane, cuts what crosses it, and puts its mirror image on the
/// other side.
pub fn symmetrize(
    mesh: &Polymesh,
    axis: Axis,
    keep_positive: bool,
    tolerance: f32,
    partner: &dyn Fn(&str) -> Option<String>,
) -> Result<Polymesh> {
    let sign = if keep_positive { 1.0 } else { -1.0 };
    let mut rework = Rework::new(mesh.clone());
    let sides: Vec<f32> = mesh
        .positions
        .iter()
        .map(|position| match position[axis.index()] * sign {
            side if side.abs() <= tolerance => 0.0,
            side => side,
        })
        .collect();
    for (point, &side) in sides.iter().enumerate() {
        if side == 0.0 {
            let mut position = mesh.positions[point];
            position[axis.index()] = 0.0;
            rework.move_point(point as u32, position);
        }
    }
    let mut crossings: FxHashMap<u32, u32> = FxHashMap::default();
    let mut kept = 0;
    for face in 0..mesh.face_count() {
        let of = |corner: usize| sides[mesh.corner_verts[corner] as usize];
        let corners = mesh.face(face);
        if corners.clone().all(|corner| of(corner) <= 0.0) {
            rework.remove_face(face);
            continue;
        }
        kept += 1;
        if corners.clone().all(|corner| of(corner) >= 0.0) {
            continue;
        }
        let mut polygon = Vec::new();
        for corner in corners {
            let next = mesh.next_corner(face, corner);
            let (here, there) = (of(corner), of(next));
            let points = [mesh.corner_verts[corner], mesh.corner_verts[next]];
            if here >= 0.0 {
                polygon.push(NewCorner::like(points[0], corner));
            }
            if here * there < 0.0 {
                let share = here / (here - there);
                let point = *crossings
                    .entry(mesh.corner_edges[corner])
                    .or_insert_with(|| {
                        let point =
                            rework.point_between(&[(points[0], 1.0 - share), (points[1], share)]);
                        let mut position = rework.mesh().positions[point as usize];
                        position[axis.index()] = 0.0;
                        rework.move_point(point, position);
                        point
                    });
                polygon.push(NewCorner::between(point, corner, next, share));
            }
        }
        match polygon.len() {
            0..3 => rework.remove_face(face),
            _ => rework.replace_face(face, polygon),
        }
    }
    if kept == 0 {
        return Err(Error::Nothing);
    }
    let half = rework.finish().mesh;
    let mut whole = half.clone();
    whole.append(&mirrored(&half, axis, partner));
    let count = half.point_count() as u32;
    let targets: Vec<u32> = (0..whole.point_count() as u32)
        .map(|point| match point.checked_sub(count) {
            Some(own) if half.positions[own as usize][axis.index()] == 0.0 => own,
            _ => point,
        })
        .collect();
    whole.merge_points(&targets, MergeData::Mix);
    Ok(whole)
}
