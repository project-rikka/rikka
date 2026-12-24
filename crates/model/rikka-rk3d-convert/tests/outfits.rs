use std::collections::BTreeMap;
use std::sync::Arc;

use rikka_model_core::glam::Vec3;
use rikka_model_core::{Model, PartSlot};
use rikka_rk3d::{Key, Mesh, Owner, Part, PartRef};
use rikka_rk3d_convert::{Error, FromModel, Purpose, add_outfit, from_model, to_model};

use rikka_vrm::Vrm;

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

#[test]
fn a_model_of_the_same_body_brings_only_what_it_lacks() {
    let mut document = document(AVATAR);
    let face: PartRef = "body/face".parse().unwrap();
    let mesh = &mut document.part_mut(&face).unwrap().mesh;
    let pieces = mesh.to_polymesh().face_components().ids;
    let faces = mesh.faces.to_vec();
    let size = |piece: u32| pieces.iter().filter(|held| **held == piece).count();
    let smallest = pieces
        .iter()
        .copied()
        .min_by_key(|&piece| size(piece))
        .unwrap();
    let is_ornament = |id: u32| {
        let face = faces.binary_search(&id);
        face.is_ok_and(|face| pieces[face] == smallest)
    };
    let ornament = faces.iter().filter(|&&id| is_ornament(id)).count();
    assert!(ornament > 0 && ornament < faces.len() / 4, "{ornament}");
    *mesh = mesh.with_faces(|id| !is_ornament(id)).without_unused();

    let added = add_outfit(&mut document, &imported(AVATAR), &FromModel::new("Again")).unwrap();
    let outfit = &document.outfits[&added.outfit];
    let slots = |parts: &BTreeMap<Key, Arc<Part>>| -> Vec<PartSlot> {
        parts.values().map(|part| part.definition.slot).collect()
    };
    assert!(slots(&outfit.parts).iter().all(|slot| !slot.is_figure()));
    let first = slots(&document.outfits[&key("default")].parts);
    assert_eq!(outfit.parts.len(), first.len() + 1);
    let brought = &outfit.parts[&key("accessories")];
    assert_eq!(brought.mesh.face_count(), ornament);
    assert!(brought.definition.bones.is_empty());
}

fn with_garments(mut model: Model, garments: bool) -> Model {
    let materials = &model.materials;
    for mesh in &mut model.meshes {
        mesh.polygons = None;
        mesh.submeshes.retain(|submesh| {
            let name = materials[submesh.material.unwrap().index()].name.as_str();
            PartSlot::guess([name]).is_garment() == garments
        });
    }
    for node in &mut model.nodes {
        let is_empty = |mesh: &rikka_model_core::Mesh| mesh.submeshes.is_empty();
        if node
            .mesh
            .is_some_and(|id| is_empty(&model.meshes[id.index()]))
        {
            node.mesh = None;
            node.skin = None;
            node.morph_weights.clear();
        }
    }
    model
}

#[test]
fn clothes_swing_on_a_body_that_only_has_their_bones() {
    let mut bare = with_garments(imported(AVATAR), false);
    bare.extensions.remove::<Vrm>().unwrap();
    let mut document = from_model(&bare, &FromModel::new("Bare")).unwrap().document;
    let added = add_outfit(&mut document, &imported(AVATAR), &FromModel::new("Dress")).unwrap();
    let swings = |parts: &BTreeMap<Key, Arc<Part>>| -> usize {
        parts
            .values()
            .map(|part| part.definition.swings.len())
            .sum()
    };
    let expected = swings(&self::document(AVATAR).outfits[&key("default")].parts);
    assert!(expected > 0);
    assert_eq!(swings(&document.outfits[&added.outfit].parts), expected);
}

#[test]
fn clothes_the_body_wears_already_are_not_added_twice() {
    let options = FromModel::new("Dressed").whole_meshes();
    let mut document = from_model(&imported(AVATAR), &options).unwrap().document;
    let clothes = with_garments(imported(AVATAR), true);
    let added = add_outfit(&mut document, &clothes, &FromModel::new("Again"));
    assert!(matches!(added, Err(Error::NothingNew)), "{added:?}");
}
