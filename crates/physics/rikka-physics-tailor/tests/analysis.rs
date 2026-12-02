use rikka_humanoid::Anatomy;
use rikka_physics_tailor::{
    Budget, ClothAnalysis, ClothAsset, ClothSettings, PieceKind, Preset, Role,
};

use crate::avatar::avatar;
use crate::support::miku;

fn has(analysis: &ClothAnalysis, kind: PieceKind, presets: &[Preset]) -> bool {
    analysis
        .pieces()
        .iter()
        .any(|piece| piece.kind == kind && presets.contains(&piece.preset))
}

const HAIR: [Preset; 4] = [
    Preset::LongHair,
    Preset::ShortHair,
    Preset::Bangs,
    Preset::Tail,
];

#[test]
fn analysis_finds_skirts_and_hair() {
    for (name, model) in [("miku", miku()), ("avatar", avatar())] {
        let analysis = ClothAnalysis::new(model, &Anatomy::recognize(model), &ClothSettings::new())
            .expect("cloth analysis");
        assert!(
            has(&analysis, PieceKind::Sheet, &[Preset::Skirt]),
            "{name}: {:#?}",
            names(&analysis)
        );
        assert!(
            has(&analysis, PieceKind::Strands, &HAIR),
            "{name}: {:#?}",
            names(&analysis)
        );
        assert!(
            analysis.vertices().any(|(_, role)| role == Role::Body),
            "{name}"
        );
        for piece in analysis.pieces() {
            assert!(piece.contains(piece.key.into()), "{name}: {}", piece.name);
            assert!(
                piece
                    .members()
                    .iter()
                    .any(|vertex| analysis.role(*vertex) == Some(Role::Free)),
                "{name}: {}",
                piece.name
            );
        }
    }
}

#[test]
fn piece_settings_follow_and_disable_piece() {
    let model = miku();
    let analysis = ClothAnalysis::new(model, &Anatomy::recognize(model), &ClothSettings::new())
        .expect("cloth analysis");
    let skirt = analysis
        .pieces()
        .iter()
        .find(|piece| piece.kind == PieceKind::Sheet && piece.preset == Preset::Skirt)
        .expect("a skirt");
    let mut cloth_settings = ClothSettings::new();
    let settings = cloth_settings.settings_mut(skirt);
    settings.enabled = false;
    settings.preset = Some(Preset::Cape);
    settings.key.vertex = u32::MAX;
    let folder = tempfile::tempdir().expect("a folder");
    let path = folder.path().join("miku.pmx.rcloth");
    cloth_settings.save(&path).expect("writable");
    let read = ClothSettings::load(&path).expect("readable");
    let again =
        ClothAnalysis::new(model, &Anatomy::recognize(model), &read).expect("cloth analysis");
    let moved = again
        .pieces()
        .iter()
        .find(|piece| piece.key == skirt.key)
        .expect("the skirt is still found");
    assert!(!moved.enabled);
    assert_eq!(moved.preset, Preset::Cape);
    assert_eq!(
        read.settings(moved).map(|settings| settings.enabled),
        Some(false)
    );
    let asset = ClothAsset::build(model, &Anatomy::recognize(model), &read, Budget::default())
        .expect("cloth asset");
    assert!(asset.pieces.iter().all(|piece| piece.key != skirt.key));
}

fn names(analysis: &ClothAnalysis) -> Vec<String> {
    analysis
        .pieces()
        .iter()
        .map(|piece| {
            format!(
                "{} {:?} {:?} {}",
                piece.name,
                piece.kind,
                piece.preset,
                piece.members().len()
            )
        })
        .collect()
}
