use rikka_model_core::glam::Vec3;
use rikka_rk3d::{Mesh, Owner};
use rikka_rk3d_convert::{FromModel, Purpose, add_outfit, from_model, to_model};

use crate::support::{AVATAR, MIKU, bounds, document, imported, key, vertices};

#[test]
fn rigid_bodies_move_with_the_clothes() {
    let mut document = document(AVATAR);
    let model = imported(MIKU);
    let options = FromModel::new("Stage");
    let source = from_model(&model, &options).unwrap().document;
    let added = add_outfit(&mut document, &model, &options).unwrap();
    let away = |mesh: &Mesh, position: Vec3| {
        let distances = mesh.positions.iter().map(|held| held.distance(position));
        distances.fold(f32::INFINITY, f32::min)
    };
    let mut farthest: f32 = 0.0;
    for (key, before) in &source.outfits[&key("default")].parts {
        let after = &document.outfits[&added.outfit].parts[key];
        let bodies = |part: &rikka_rk3d::Part| {
            let mmd = part.definition.targets.mmd.clone();
            mmd.unwrap_or_default().bodies
        };
        for (old, new) in bodies(before).iter().zip(&bodies(after)) {
            let (one, other) = (
                away(&before.mesh, old.position),
                away(&after.mesh, new.position),
            );
            assert!((one - other).abs() < 0.03, "{}: {one} {other}", old.name);
            farthest = farthest.max(old.position.distance(new.position));
        }
    }
    assert!(farthest > 0.05, "{farthest}");
}

#[test]
fn models_of_one_file_are_told_apart() {
    let model = imported(MIKU);
    let options = FromModel::new("Miku").source("pack", rikka_rk3d::Digest([7; 32]));
    let id = |member: &str| {
        let options = options.clone().member(member);
        from_model(&model, &options).unwrap().document.info.id
    };
    assert_eq!(id("one"), id("one"));
    assert_ne!(id("one"), id("other"));
}

#[test]
fn clothes_of_another_model_fit_the_body() {
    let mut document = document(AVATAR);
    let before = document.clone();
    let model = imported(MIKU);
    let added = add_outfit(&mut document, &model, &FromModel::new("Stage")).unwrap();
    assert_eq!(added.outfit, key("stage"));
    assert!(added.bones.len() > 10);
    assert!(!added.warnings.is_empty());

    let outfit = &document.outfits[&added.outfit];
    assert_eq!(outfit.definition.name, "Stage");
    assert!(
        outfit
            .parts
            .values()
            .all(|part| !part.definition.slot.is_figure())
    );
    for (_, part) in document
        .parts()
        .filter(|(place, _)| place.owner == Owner::Outfit(added.outfit.clone()))
    {
        assert!(
            part.definition
                .materials
                .iter()
                .all(|slot| { slot.material.to_string().starts_with("stage#") })
        );
    }
    assert_eq!(document.body, before.body);

    let dressed = to_model(&document, Some(&added.outfit), Purpose::View).unwrap();
    let (body, whole) = (
        bounds(&vertices(&to_model(&before, None, Purpose::View).unwrap())),
        bounds(&vertices(&dressed)),
    );
    let grown = whole.size() - body.size();
    assert!(grown.max_element() < 0.6, "{grown}");
    document.to_bytes().unwrap();
}
