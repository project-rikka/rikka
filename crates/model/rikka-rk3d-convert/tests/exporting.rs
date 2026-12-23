use rikka_mmd::{Pmx, PmxBlend, PmxBoneFlags, PmxOffsets};
use rikka_model_core::glam::{Vec3, Vec4};
use rikka_model_core::{Instance, Model, NodeId};
use rikka_rk3d::{Key, RestPose};
use rikka_rk3d_convert::{Error, Purpose, to_model};
use rikka_vrm::Vrm;
use std::sync::Arc;

use crate::support::{
    AVATAR, FOX, KNIGHT, MIKU, assert_same_cloud, bounds, document, imported, key, round_trip,
    vertices,
};

fn worn(name: &str, purpose: Purpose) -> Model {
    let document = document(name);
    let outfit: Option<Key> = document.info.default_outfit.clone();
    to_model(&document, outfit.as_ref(), purpose).unwrap()
}

#[test]
fn shown_model_looks_like_its_source() {
    for name in [AVATAR, MIKU, KNIGHT, FOX] {
        let source = imported(name);
        let shown = worn(name, Purpose::View);
        assert_same_cloud(&vertices(&source), &vertices(&shown), 2e-3, name);
    }
}

#[test]
fn vrm_round_trip_keeps_shape_and_expressions() {
    let source = imported(AVATAR);
    let written = round_trip(&worn(AVATAR, Purpose::Vrm), "avatar.vrm");
    assert_same_cloud(&vertices(&source), &vertices(&written), 2e-3, "avatar");
    let (before, after) = (
        source.extensions.get::<Vrm>().unwrap(),
        written.extensions.get::<Vrm>().unwrap(),
    );
    assert_eq!(before.meta.name, after.meta.name);
    assert_eq!(before.humanoid.len(), after.humanoid.len());
    assert_eq!(before.expressions.len(), after.expressions.len());
    for expression in &before.expressions {
        let found = after.expression(&expression.name).unwrap();
        assert_eq!(
            expression.morph_binds.is_empty(),
            found.morph_binds.is_empty(),
            "{}",
            expression.name
        );
        assert_eq!(expression.is_binary, found.is_binary);
    }
    let joints = |vrm: &Vrm| -> usize {
        vrm.spring_bone
            .springs
            .iter()
            .map(|spring| spring.joints.len())
            .sum()
    };
    assert_eq!(joints(before), joints(after));
    assert_eq!(
        before.spring_bone.colliders.len(),
        after.spring_bone.colliders.len()
    );
}

fn is_idle(offsets: &PmxOffsets) -> bool {
    let PmxOffsets::Material(offsets) = offsets else {
        return false;
    };
    offsets.iter().all(|offset| {
        let still = match offset.blend {
            PmxBlend::Multiply => 1.0,
            PmxBlend::Add => 0.0,
        };
        let tints = [offset.texture_tint, offset.sphere_tint, offset.toon_tint];
        offset.diffuse == Vec4::splat(still)
            && offset.specular == Vec3::splat(still)
            && offset.specular_power == still
            && offset.ambient == Vec3::splat(still)
            && offset.edge_color == Vec4::splat(still)
            && offset.edge_size == still
            && tints.iter().all(|tint| *tint == Vec4::splat(still))
    })
}

#[test]
fn pmx_round_trip_keeps_rig_and_physics() {
    let source = imported(MIKU);
    let written = round_trip(&worn(MIKU, Purpose::Mmd), "miku.pmx");
    assert_same_cloud(&vertices(&source), &vertices(&written), 2e-3, "miku");
    let (before, after) = (
        source.extensions.get::<Pmx>().unwrap(),
        written.extensions.get::<Pmx>().unwrap(),
    );
    let names =
        |pmx: &Pmx| -> Vec<String> { pmx.bones.iter().map(|bone| bone.name.clone()).collect() };
    assert_eq!(names(before), names(after));
    for (index, (one, other)) in before.bones.iter().zip(&after.bones).enumerate() {
        let append = one
            .append
            .filter(|append| append.parent < before.bones.len() && append.parent != index);
        let mut flags = one.flags;
        if append.is_none() {
            flags.set(PmxBoneFlags::APPEND_ROTATE, false);
            flags.set(PmxBoneFlags::APPEND_TRANSLATE, false);
        }
        assert_eq!(flags, other.flags, "{}", one.name);
        assert_eq!(one.parent, other.parent, "{}", one.name);
        assert_eq!(append, other.append, "{}", one.name);
        assert_eq!(one.layer, other.layer, "{}", one.name);
        assert_eq!(
            one.ik
                .as_ref()
                .map(|ik| (ik.target, ik.loops, ik.links.len())),
            other
                .ik
                .as_ref()
                .map(|ik| (ik.target, ik.loops, ik.links.len())),
            "{}",
            one.name
        );
        assert!(one.position.distance(other.position) < 1e-4, "{}", one.name);
    }
    assert_eq!(before.morphs.len(), after.morphs.len());
    for (one, other) in before.morphs.iter().zip(&after.morphs) {
        assert_eq!((&one.name, one.panel), (&other.name, other.panel));
        if is_idle(&one.offsets) {
            continue;
        }
        assert_eq!(
            std::mem::discriminant(&one.offsets),
            std::mem::discriminant(&other.offsets),
            "{}",
            one.name
        );
    }
    assert_eq!(before.rigid_bodies.len(), after.rigid_bodies.len());
    assert_eq!(before.joints.len(), after.joints.len());
    let materials = |pmx: &Pmx| -> Vec<(String, u8, f32)> {
        pmx.materials
            .iter()
            .map(|held| (held.name.clone(), held.flags.0, held.edge_size))
            .collect()
    };
    assert_eq!(materials(before), materials(after));
}

#[test]
fn avatar_becomes_a_figure_for_mmd() {
    let model = worn(AVATAR, Purpose::Mmd);
    let written = round_trip(&model, "avatar.pmx");
    let pmx = written.extensions.get::<Pmx>().unwrap();
    for name in [
        "センター",
        "上半身",
        "下半身",
        "首",
        "頭",
        "左腕",
        "左ひじ",
        "左足ＩＫ",
    ] {
        assert!(pmx.bone(name).is_some(), "{name}");
    }
    assert!(pmx.morphs.iter().any(|morph| morph.name == "あ"));
    assert!(!pmx.rigid_bodies.is_empty());
    let position = |name: &str| pmx.bone(name).unwrap().position;
    let arm = position("左手首") - position("左腕");
    assert!(arm.y < -0.3 * arm.x.abs(), "arms rest lowered: {arm}");
    let height = |model: &Model| bounds(&vertices(model)).size().y;
    assert!((height(&written) - height(&imported(AVATAR))).abs() < 0.05);
}

#[test]
fn mmd_figure_becomes_an_avatar() {
    let model = worn(MIKU, Purpose::Vrm);
    let written = round_trip(&model, "miku.vrm");
    let vrm = written.extensions.get::<Vrm>().unwrap();
    assert!(vrm.humanoid.missing().next().is_none());
    let worlds = written.world_transforms();
    let place = |bone| worlds[vrm.bone(bone).unwrap().index()].w_axis.truncate();
    let arm = place(rikka_model_core::HumanBone::LeftHand)
        - place(rikka_model_core::HumanBone::LeftUpperArm);
    assert!(arm.y.abs() < 0.05 * arm.x.abs(), "arms rest level: {arm}");
}

#[test]
fn vrm_refuses_figures_without_a_t_pose() {
    let mut document = document(MIKU);
    document.poses.clear();
    let outfit = key("default");
    let refused = to_model(&document, Some(&outfit), Purpose::Vrm);
    assert!(matches!(refused, Err(Error::NoTPose)));
    document.body.skeleton.rest_pose = RestPose::T;
    assert!(to_model(&document, Some(&outfit), Purpose::Vrm).is_ok());
}

#[test]
fn engines_get_the_shape_through_fbx_and_gltf() {
    for (source, file) in [
        (KNIGHT, "knight.fbx"),
        (FOX, "fox.glb"),
        (AVATAR, "avatar.fbx"),
    ] {
        let written = round_trip(&worn(source, Purpose::Engine), file);
        assert_same_cloud(
            &vertices(&imported(source)),
            &vertices(&written),
            2e-3,
            file,
        );
    }
}

#[test]
fn animated_props_move_as_before() {
    let source = Arc::new(imported(FOX));
    let shown = Arc::new(worn(FOX, Purpose::View));
    assert_eq!(source.animations.len(), shown.animations.len());
    let posed = |model: &Arc<Model>, name: &str| {
        let id = model.find_animation(name).unwrap();
        let mut instance = Instance::new(Arc::clone(model));
        model.animation(id).apply(0.3, instance.pose_mut());
        instance.refresh();
        let mut model = Model::clone(model);
        for index in 0..model.nodes.len() {
            model.nodes[index].transform = instance.pose().local(NodeId(index as u32));
        }
        vertices(&model)
    };
    for animation in &source.animations {
        assert_same_cloud(
            &posed(&source, &animation.name),
            &posed(&shown, &animation.name),
            5e-3,
            &animation.name,
        );
    }
}
