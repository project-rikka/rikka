use rikka_model_core::Model;
use rikka_physics_tailor::{ClothAsset, PieceKind};

use crate::avatar::{avatar, avatar_asset};
use crate::support::{build_asset, miku, miku_asset};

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
fn build_is_deterministic() {
    assert_eq!(&build_asset(miku()), miku_asset());
    assert_eq!(&build_asset(avatar()), avatar_asset());
}
