use rikka_physics_tailor::{Particle, Piece, Preset};

use crate::support::miku_asset;

const UNHANGABLE: f32 = 0.98;
const HANGING_SHARE: f32 = 0.7;
const WAIST_DEPTH: f32 = 0.5;

fn risen(piece: &Piece) -> impl Iterator<Item = &Particle> {
    let top = piece
        .particles
        .iter()
        .filter(|particle| particle.pinned)
        .map(|particle| particle.rest.y)
        .fold(f32::NEG_INFINITY, f32::max);
    piece
        .particles
        .iter()
        .filter(move |particle| !particle.pinned && particle.rest.y > top)
}

#[test]
fn supports_are_finite_and_pins_carry_none() {
    for piece in &miku_asset().pieces {
        for (index, particle) in piece.particles.iter().enumerate() {
            assert!(
                particle.support.is_finite(),
                "{} particle {index}: support {}",
                piece.name,
                particle.support
            );
            if particle.pinned {
                assert_eq!(
                    particle.support.to_array(),
                    [0.0; 3],
                    "{} pinned particle {index}",
                    piece.name
                );
            }
        }
    }
}

#[test]
fn cloth_above_its_pins_is_fully_supported_while_a_skirt_mostly_hangs() {
    let asset = miku_asset();
    let (mass, lifted) =
        asset
            .pieces
            .iter()
            .flat_map(risen)
            .fold((0.0, 0.0), |(mass, lifted), particle| {
                (
                    mass + particle.mass,
                    lifted + particle.mass * particle.support.y,
                )
            });
    assert!(mass > 0.0, "no cloth of the sample rises above its pins");
    let unhangable = lifted / mass;
    assert!(
        unhangable >= UNHANGABLE,
        "cloth above every pin of its piece is supported by only {unhangable} of its weight"
    );

    let skirt = asset
        .pieces
        .iter()
        .find(|piece| piece.preset == Preset::Skirt)
        .expect("the sample wears a skirt");
    let waist: Vec<f32> = skirt
        .particles
        .iter()
        .filter(|particle| !particle.pinned && particle.depth < WAIST_DEPTH)
        .map(|particle| particle.support.length())
        .collect();
    assert!(
        !waist.is_empty(),
        "the skirt has no loose cloth near its waist"
    );
    let hanging = waist.iter().sum::<f32>() / waist.len() as f32;
    assert!(
        hanging < HANGING_SHARE * unhangable,
        "the skirt's upper half needs {hanging} of its weight supported against {unhangable} above the pins"
    );
}
