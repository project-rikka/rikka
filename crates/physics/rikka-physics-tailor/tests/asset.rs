use glam::Vec3;
use rikka_humanoid::Anatomy;
use rikka_model_core::{Model, NodeId};
use rikka_physics_tailor::{ClothAnalysis, ClothAsset, ClothSettings, PieceKind, Role, VertexKey};
use rikka_spatial::TriangleBvh;

use crate::avatar::{avatar, avatar_asset};
use crate::support::{build_asset, miku, miku_asset};

const FOLLOWED: f32 = 0.007;
const SEAM: usize = 2;

fn samples() -> [(&'static str, &'static Model, &'static ClothAsset); 2] {
    [
        ("miku", miku(), miku_asset()),
        ("avatar", avatar(), avatar_asset()),
    ]
}

#[test]
fn cloth_asset_has_hair_garments_and_body() {
    for (name, _, asset) in samples() {
        assert!(
            asset
                .pieces
                .iter()
                .any(|piece| piece.kind == PieceKind::Strands && !piece.particles.is_empty()),
            "{name} has no hair"
        );
        assert!(
            asset
                .pieces
                .iter()
                .any(|piece| piece.kind == PieceKind::Sheet && !piece.particles.is_empty()),
            "{name} has no garment"
        );
        assert!(!asset.body.triangles.is_empty(), "{name} has no body");
        assert!(
            !asset.body.colliders.is_empty(),
            "{name} has no body colliders"
        );
        assert_eq!(asset.rest_worlds.len(), samples_nodes(name));
    }
}

fn samples_nodes(name: &str) -> usize {
    match name {
        "miku" => miku().nodes.len(),
        _ => avatar().nodes.len(),
    }
}

#[test]
fn free_particles_are_tethered_to_pins() {
    for (name, _, asset) in samples() {
        for piece in &asset.pieces {
            let mut tethered = vec![false; piece.particles.len()];
            for tether in &piece.tethers {
                let particle = &piece.particles[tether.particle as usize];
                let anchor = &piece.particles[tether.anchor as usize];
                assert!(anchor.pinned && !particle.pinned, "{name} {}", piece.name);
                assert!(
                    tether.length + 1e-5 >= particle.rest.distance(anchor.rest),
                    "{name} {}: a tether is shorter than the straight line",
                    piece.name
                );
                tethered[tether.particle as usize] = true;
            }
            for (particle, is_tethered) in piece.particles.iter().zip(&tethered) {
                assert_eq!(particle.pinned, !is_tethered, "{name} {}", piece.name);
            }
            assert!(
                piece.particles.iter().any(|particle| particle.pinned),
                "{name} {}",
                piece.name
            );
        }
    }
}

#[test]
fn sheets_hang_from_seams_rather_than_single_points() {
    for (name, _, asset) in samples() {
        for piece in &asset.pieces {
            if piece.kind != PieceKind::Sheet {
                continue;
            }
            let mut parts: Vec<usize> = (0..piece.particles.len()).collect();
            let mut joined = true;
            while joined {
                joined = false;
                for edge in &piece.edges {
                    let [a, b] = edge.ends.map(|end| parts[end as usize]);
                    if a != b {
                        parts[edge.ends[0] as usize] = a.min(b);
                        parts[edge.ends[1] as usize] = a.min(b);
                        joined = true;
                    }
                }
            }
            let mut members = vec![0usize; piece.particles.len()];
            let mut pins = vec![0usize; piece.particles.len()];
            for (particle, part) in piece.particles.iter().zip(&parts) {
                members[*part] += 1;
                pins[*part] += usize::from(particle.pinned);
            }
            for (members, pinned) in members.into_iter().zip(pins) {
                assert!(
                    members <= SEAM || pinned >= SEAM,
                    "{name} {}: {members} particles hang from {pinned} pins",
                    piece.name
                );
            }
        }
    }
}

#[test]
fn body_follows_the_drawn_skin() {
    for (name, model, asset) in samples() {
        let analysis = ClothAnalysis::new(model, &Anatomy::recognize(model), &ClothSettings::new())
            .expect("sample analyses");
        let skin = rest_skin(model, &analysis);
        let body = TriangleBvh::new(
            asset
                .body
                .vertices
                .iter()
                .map(|vertex| vertex.rest)
                .collect(),
            asset.body.triangles.clone(),
        )
        .expect("the collision body is a valid mesh");
        let far = skin
            .iter()
            .filter(|point| body.closest_point(**point, FOLLOWED).is_none())
            .count();
        assert!(
            far * 100 <= skin.len(),
            "{name}: {far} of {} drawn skin vertices lie farther than {FOLLOWED} m from the collision body",
            skin.len()
        );
    }
}

fn rest_skin(model: &Model, analysis: &ClothAnalysis) -> Vec<Vec3> {
    let worlds = model.world_transforms();
    let mut skin = Vec::new();
    for (index, node) in model.nodes.iter().enumerate() {
        let Some(mesh) = node.mesh else {
            continue;
        };
        let id = NodeId(index as u32);
        let vertices = &model.mesh(mesh).vertices;
        for (vertex, position) in vertices.positions.iter().enumerate() {
            if analysis.role(VertexKey::new(id, vertex as u32)) != Some(Role::Body) {
                continue;
            }
            let skinned = node
                .skin
                .map(|skin_id| model.skin(skin_id))
                .and_then(|binding| {
                    let influences: Vec<(usize, f32)> = vertices
                        .influences(vertex)?
                        .into_iter()
                        .map(|(joint, weight)| (usize::from(joint), weight))
                        .filter(|(joint, weight)| *weight > 0.0 && *joint < binding.joints.len())
                        .collect();
                    let total: f32 = influences.iter().map(|(_, weight)| weight).sum();
                    (total > 0.0).then(|| {
                        influences
                            .iter()
                            .map(|(joint, weight)| {
                                (worlds[binding.joints[*joint].index()]
                                    * binding.inverse_bind[*joint])
                                    .transform_point3(*position)
                                    * (weight / total)
                            })
                            .sum()
                    })
                });
            skin.push(skinned.unwrap_or_else(|| worlds[index].transform_point3(*position)));
        }
    }
    skin
}

#[test]
fn build_is_deterministic() {
    assert_eq!(&build_asset(miku()), miku_asset());
    assert_eq!(&build_asset(avatar()), avatar_asset());
}
