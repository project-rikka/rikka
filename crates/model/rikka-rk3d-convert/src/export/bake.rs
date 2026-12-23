use glam::Vec3;
use rikka_rk3d::{CornerId, Key, Mesh, Morph, MorphShape};
use rustc_hash::FxHashMap;

type Corners = FxHashMap<CornerId, usize>;

pub(crate) fn shares(morph: &Morph, weight: f32) -> Vec<(&MorphShape, f32)> {
    let mut stops: Vec<(f32, &MorphShape)> = morph
        .between
        .values()
        .map(|between| (between.weight, &between.shape))
        .chain([(1.0, &morph.shape)])
        .collect();
    stops.sort_by(|(one, _), (other, _)| one.total_cmp(other));
    let (first, first_shape) = stops[0];
    if weight <= first {
        return vec![(first_shape, weight / first)];
    }
    match stops.windows(2).find(|pair| weight <= pair[1].0) {
        Some(pair) => {
            let share = (weight - pair[0].0) / (pair[1].0 - pair[0].0);
            vec![(pair[0].1, 1.0 - share), (pair[1].1, share)]
        }
        None => vec![(&morph.shape, weight)],
    }
}

pub(crate) struct Fixed {
    pub(crate) morph: Key,
    pub(crate) value: f32,
    pub(crate) stays: bool,
}

pub(crate) fn fix_morphs(mesh: &mut Mesh, fixed: &[Fixed]) {
    let morphs = mesh.morphs.clone();
    let mut corners = None;
    for fixed in fixed {
        let Some(morph) = morphs.iter().find(|morph| morph.key == fixed.morph) else {
            continue;
        };
        for (shape, share) in shares(morph, fixed.value) {
            add(mesh, shape, share, &mut corners);
        }
        if !fixed.stays {
            mesh.morphs.retain(|morph| morph.key != fixed.morph);
        }
    }
}

fn add(mesh: &mut Mesh, shape: &MorphShape, share: f32, corners: &mut Option<Corners>) {
    let places: Vec<Option<usize>> = shape
        .points
        .iter()
        .map(|&id| mesh.point_index(id))
        .collect();
    let mut positions = mesh.positions.edit();
    for (place, delta) in places.iter().zip(shape.positions.iter()) {
        if let Some(place) = place {
            positions[*place] += *delta * share;
        }
    }
    drop(positions);
    let has_uvs = !shape.uvs.is_empty();
    if (mesh.normals.is_empty() || shape.normals.corners.is_empty()) && !has_uvs {
        return;
    }
    let corners = corners.get_or_insert_with(|| {
        mesh.corner_ids()
            .into_iter()
            .enumerate()
            .map(|(corner, id)| (id, corner))
            .collect()
    });
    if !mesh.normals.is_empty() {
        let mut normals = mesh.normals.edit();
        for (id, delta) in shape
            .normals
            .corners
            .iter()
            .zip(shape.normals.values.iter())
        {
            if let Some(&corner) = corners.get(id) {
                normals[corner] = (normals[corner] + *delta * share).normalize_or(Vec3::Y);
            }
        }
    }
    for map in &mut mesh.uv_maps {
        if let Some(deltas) = shape.uvs.get(&map.key) {
            let mut values = map.values.edit();
            for (id, delta) in deltas.corners.iter().zip(deltas.values.iter()) {
                if let Some(&corner) = corners.get(id) {
                    values[corner] += *delta * share;
                }
            }
        }
    }
}
