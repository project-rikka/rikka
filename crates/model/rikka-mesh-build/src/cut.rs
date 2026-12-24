use rikka_polymesh::Polymesh;
use rustc_hash::FxHashMap;

use crate::error::{Error, Result};
use crate::rework::{NewCorner, Rework, Reworked};

/// Cuts a row of quads lengthwise, starting at an edge the cut crosses. `shares` say where along
/// that edge, from its first point to its second.
pub fn loop_cut(mesh: &Polymesh, edge: usize, shares: &[f32]) -> Result<Reworked> {
    let crossed = ring(mesh, edge);
    if crossed.faces.is_empty() {
        return Err(Error::NoRing);
    }
    let mut shares: Vec<f32> = shares.to_vec();
    shares.sort_by(f32::total_cmp);
    let mut rework = Rework::new(mesh.clone());
    let cuts: FxHashMap<usize, (u32, Vec<u32>)> = crossed
        .edges
        .iter()
        .map(|&(edge, start)| {
            let [a, b] = mesh.edges[edge];
            let end = if a == start { b } else { a };
            let points = shares
                .iter()
                .map(|&share| rework.point_between(&[(start, 1.0 - share), (end, share)]))
                .collect();
            (edge, (start, points))
        })
        .collect();
    let edge_faces = mesh.edge_faces();
    let mut around: Vec<u32> = crossed
        .edges
        .iter()
        .flat_map(|&(edge, _)| edge_faces.get(edge).to_vec())
        .filter(|&face| !crossed.faces.contains(&(face as usize)))
        .collect();
    around.sort_unstable();
    around.dedup();
    for face in around {
        let mut corners = Vec::new();
        for corner in mesh.face(face as usize) {
            corners.push(NewCorner::like(mesh.corner_verts[corner], corner));
            corners.extend(along(mesh, face as usize, corner, &cuts, &shares));
        }
        rework.replace_face(face as usize, corners);
    }
    for &face in &crossed.faces {
        let corners: Vec<usize> = mesh.face(face).collect();
        let Some(entry) = (0..2).find(|&at| {
            cuts.contains_key(&(mesh.corner_edges[corners[at]] as usize))
                && cuts.contains_key(&(mesh.corner_edges[corners[at + 2]] as usize))
        }) else {
            continue;
        };
        let near = along(mesh, face, corners[entry], &cuts, &shares);
        let mut far = along(mesh, face, corners[entry + 2], &cuts, &shares);
        far.reverse();
        let like = |at: usize| {
            let corner = corners[at % 4];
            NewCorner::like(mesh.corner_verts[corner], corner)
        };
        let mut lower = vec![like(entry)];
        lower.extend(near);
        lower.push(like(entry + 1));
        let mut upper = vec![like(entry + 3)];
        upper.extend(far);
        upper.push(like(entry + 2));
        let side = |at: usize| along(mesh, face, corners[at % 4], &cuts, &shares);
        let last = lower.len() - 2;
        for at in 0..=last {
            let mut band = vec![lower[at].clone(), lower[at + 1].clone()];
            if at == last {
                band.extend(side(entry + 1));
            }
            band.extend([upper[at + 1].clone(), upper[at].clone()]);
            if at == 0 {
                band.extend(side(entry + 3));
            }
            match at {
                0 => rework.replace_face(face, band),
                _ => rework.add_face(Some(face), band),
            }
        }
    }
    Ok(rework.finish())
}

fn along(
    mesh: &Polymesh,
    face: usize,
    corner: usize,
    cuts: &FxHashMap<usize, (u32, Vec<u32>)>,
    shares: &[f32],
) -> Vec<NewCorner> {
    let Some((start, points)) = cuts.get(&(mesh.corner_edges[corner] as usize)) else {
        return Vec::new();
    };
    let next = mesh.next_corner(face, corner);
    let forward = mesh.corner_verts[corner] == *start;
    let corners = points.iter().zip(shares).map(|(&point, &share)| {
        let share = if forward { share } else { 1.0 - share };
        NewCorner::between(point, corner, next, share)
    });
    match forward {
        true => corners.collect(),
        false => corners.rev().collect(),
    }
}

struct Crossed {
    faces: Vec<usize>,
    edges: Vec<(usize, u32)>,
}

fn ring(mesh: &Polymesh, edge: usize) -> Crossed {
    let edge_faces = mesh.edge_faces();
    let mut crossed = Crossed {
        faces: Vec::new(),
        edges: vec![(edge, mesh.edges[edge][0])],
    };
    for &first in edge_faces.get(edge).iter().take(2) {
        let (mut face, mut entry, mut start) = (first as usize, edge, mesh.edges[edge][0]);
        while mesh.face_size(face) == 4 && !crossed.faces.contains(&face) {
            let corners: Vec<usize> = mesh.face(face).collect();
            let Some(at) = corners
                .iter()
                .position(|&corner| mesh.corner_edges[corner] as usize == entry)
            else {
                break;
            };
            crossed.faces.push(face);
            let far = corners[(at + 2) % 4];
            let forward = mesh.corner_verts[corners[at]] == start;
            let far_start = match forward {
                true => mesh.corner_verts[corners[(at + 3) % 4]],
                false => mesh.corner_verts[far],
            };
            let exit = mesh.corner_edges[far] as usize;
            if crossed.edges.iter().any(|&(known, _)| known == exit) {
                break;
            }
            crossed.edges.push((exit, far_start));
            let onward = edge_faces.get(exit);
            let Some(&next) = onward.iter().find(|&&other| other as usize != face) else {
                break;
            };
            if onward.len() != 2 {
                break;
            }
            (face, entry, start) = (next as usize, exit, far_start);
        }
    }
    crossed
}
