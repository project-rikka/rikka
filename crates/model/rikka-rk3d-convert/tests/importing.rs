use rikka_mmd::{Pmx, PmxMorph};
use rikka_model_core::glam::Vec3;
use rikka_model_core::{HumanBone, MorphTarget, Outline, OutlineWidth, Shading, Toon, Unlit};
use rikka_rk3d::{
    Document, MmdPanel, MmdTail, ModelKind, Owner, PartRef, PoseRole, RestPose, Role, Rule, Viseme,
};
use rikka_rk3d_convert::{FromModel, Purpose, from_model, to_model};

use crate::support::{AVATAR, FOX, KNIGHT, MIKU, converted, document, imported, key};

#[test]
fn converted_models_can_be_saved_and_read_back() {
    for name in [AVATAR, MIKU, KNIGHT, FOX] {
        let document = document(name);
        let bytes = document.to_bytes().unwrap();
        let read = Document::from_bytes(&bytes).unwrap();
        assert_eq!(read.document, document, "{name}");
    }
}

#[test]
fn unlit_surfaces_and_see_through_outlines_survive_the_file() {
    let shadings = [
        Shading::Unlit(Unlit {
            transparent_depth_write: true,
            render_order: 3,
            ..Unlit::default()
        }),
        Shading::Toon(Toon {
            outline: Outline {
                width: OutlineWidth::World(0.001),
                opacity: 0.4,
                ..Outline::default()
            },
            ..Toon::default()
        }),
    ];
    for shading in shadings {
        let mut source = imported(FOX);
        for material in &mut source.materials {
            material.shading = shading;
        }
        let held = from_model(&source, &FromModel::new("Fox"))
            .unwrap()
            .document;
        let read = Document::from_bytes(&held.to_bytes().unwrap()).unwrap();
        let shown = to_model(&read.document, None, Purpose::View).unwrap();
        assert!(!shown.materials.is_empty());
        for material in &shown.materials {
            assert_eq!(material.shading, shading);
        }
    }
}

#[test]
fn same_file_gives_same_document() {
    let (one, other) = (document(MIKU), document(MIKU));
    assert_eq!(one.fingerprint().unwrap(), other.fingerprint().unwrap());
}

#[test]
fn avatar_keeps_what_vrm_says() {
    let document = document(AVATAR);
    assert_eq!(document.info.kind, ModelKind::Character);
    assert_eq!(document.body.skeleton.rest_pose, RestPose::T);
    let human = |bone: HumanBone| {
        document
            .body
            .skeleton
            .bones
            .iter()
            .find(|held| held.human == Some(bone))
            .map(|held| held.key.to_string())
    };
    assert_eq!(human(HumanBone::Hips).as_deref(), Some("hips"));
    assert_eq!(
        human(HumanBone::LeftUpperArm).as_deref(),
        Some("left-upper-arm")
    );
    let mouth = document
        .body
        .expressions
        .iter()
        .find(|held| held.roles.contains(&Role::Viseme { sound: Viseme::Aa }))
        .unwrap();
    assert!(!mouth.morphs.is_empty());
    let swings: usize = document
        .parts()
        .map(|(_, part)| part.definition.swings.len())
        .sum();
    assert!(swings > 0);
    assert!(document.targets.vrm.is_some());
    assert!(
        document
            .poses
            .values()
            .any(|pose| pose.role == Some(PoseRole::APose))
    );
}

#[test]
fn clothes_part_from_the_body_with_their_bones() {
    let document = document(MIKU);
    let outfit = &document.outfits[&key("default")];
    assert!(!outfit.parts.is_empty());
    let summary: Vec<String> = document
        .parts()
        .map(|(place, part)| format!("{place} {}", part.definition.bones.len()))
        .collect();
    let owned: usize = outfit
        .parts
        .values()
        .map(|part| part.definition.bones.len())
        .sum();
    assert!(owned > 0, "{summary:?}");
    let resolved = document.resolve(Some(&key("default"))).unwrap();
    assert_eq!(resolved.parts.len(), document.parts().count());
    assert!(resolved.is_complete());
    let bare = document.resolve(None).unwrap();
    assert!(bare.parts.keys().all(|place| place.owner == Owner::Body));
}

#[test]
fn mmd_data_is_kept() {
    let document = document(MIKU);
    let mmd = document.targets.mmd.as_ref().unwrap();
    assert!(
        mmd.bones
            .iter()
            .any(|bone| matches!(bone.tail, MmdTail::Bone { .. }))
    );
    let constraints: Vec<&Rule> = document
        .body
        .skeleton
        .constraints
        .iter()
        .map(|constraint| &constraint.rule)
        .collect();
    assert!(
        constraints
            .iter()
            .any(|rule| matches!(rule, Rule::Ik { .. }))
    );
    let bodies: usize = document
        .parts()
        .filter_map(|(_, part)| part.definition.targets.mmd.as_ref())
        .map(|mmd| mmd.bodies.len())
        .sum();
    assert!(bodies > 0);
    assert_eq!(document.body.skeleton.rest_pose, RestPose::A);
}

#[test]
fn props_stay_whole() {
    let converted = converted(FOX);
    let document = converted.document;
    assert!(document.outfits.is_empty());
    assert!(!document.animations.is_empty());
    let (place, part) = document.parts().next().unwrap();
    assert_eq!(place, PartRef::new(Owner::Body, place.part.clone()));
    assert!(part.mesh.weights.is_some());
}

#[test]
fn morphs_of_a_face_become_expressions() {
    let mut model = imported(MIKU);
    let morphs = model.extensions.remove::<Pmx>().unwrap().morphs;
    let mesh = &mut model.meshes[0];
    let positions = &mesh.vertices.positions;
    let lowest = (0..positions.len())
        .min_by(|&one, &other| positions[one].y.total_cmp(&positions[other].y))
        .unwrap();
    let mut feet = MorphTarget::new("Bigger feet");
    feet.push(lowest as u32, Vec3::Z * 0.1, None);
    mesh.morph_targets.push(feet);
    let mut targets = mesh.morph_targets.iter_mut();
    targets.find(|held| held.name == "笑い").unwrap().name = "あ".to_owned();

    let document = from_model(&model, &FromModel::new("Miku"))
        .unwrap()
        .document;
    let expressions = &document.body.expressions;
    let find = |name: &str| expressions.iter().find(|held| held.name == name);
    let blink = find("まばたき").unwrap();
    assert_eq!(blink.key, key("blink"));
    assert!(!blink.morphs.is_empty());
    let preset = |name: &str| Role::Vrm {
        preset: name.to_owned(),
    };
    let listed = |panel: MmdPanel| Role::Mmd { panel };
    assert_eq!(blink.roles, [preset("blink"), listed(MmdPanel::Eye)]);
    let mouth = find("あ").unwrap();
    let sound = Role::Viseme { sound: Viseme::Aa };
    assert_eq!(mouth.roles, [preset("aa"), sound, listed(MmdPanel::Mouth)]);
    assert!(find("Bigger feet").is_none());

    let written = to_model(&document, None, Purpose::Mmd).unwrap();
    let written = &written.extensions.get::<Pmx>().unwrap().morphs;
    let of = |morphs: &[PmxMorph]| {
        let blink = morphs.iter().find(|morph| morph.name == "まばたき");
        blink.map(|morph| morph.panel)
    };
    assert_eq!(of(written), of(&morphs));
}
