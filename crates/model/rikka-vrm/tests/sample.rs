use std::sync::Arc;

use rikka_model_core::glam::{Quat, Vec3};
use rikka_model_core::{HumanBone, Instance, Model, NodeId};
use rikka_vrm::{
    ColliderShape, Constraint, ExpressionPreset, Expressive, ExtendedCollider, ExtendedColliders,
    ExtendedShape, Vrm, VrmExporter, VrmLegacyExporter, VrmVersion,
};

use crate::schema;
use crate::support::{
    assert_materials_close, avatar, close, close_vec, document, export, has_warning, import,
    placed_vertices, vrm,
};

fn world_point(model: &Model, node: NodeId, offset: Vec3) -> Vec3 {
    model.world_transforms()[node.index()].transform_point3(offset)
}

#[test]
fn vrm_metadata_round_trips() {
    let model = avatar();
    let again = import(export(&model, VrmExporter).bytes);

    let (before, after) = (vrm(&model), vrm(&again));
    assert_eq!(before.meta, after.meta);
    assert_eq!(before.humanoid, after.humanoid);
    assert_eq!(before.look_at, after.look_at);
    assert_eq!(before.spring_bone, after.spring_bone);
    assert_eq!(before.constraints, after.constraints);
    assert_eq!(before.expressions.len(), after.expressions.len());
    assert_eq!(model.materials, again.materials);
    assert_eq!(model.vertex_count(), again.vertex_count());
}

#[test]
fn expressions_look_at_and_constraints_drive_the_avatar() {
    let model = Arc::new(avatar());
    let bind = vrm(&model)
        .expression(&ExpressionPreset::Aa.into())
        .expect("the aa expression")
        .morph_binds
        .first()
        .copied()
        .expect("a morph target");
    let eye = vrm(&model).bone(HumanBone::LeftEye).expect("a left eye");
    let roll = vrm(&model)
        .constraints
        .iter()
        .find(|node_constraint| matches!(node_constraint.constraint, Constraint::Roll { .. }))
        .copied()
        .expect("a roll constraint");

    let mut instance = Instance::new(Arc::clone(&model));
    let (ahead, rolled_at_rest) = (instance.world(eye), instance.world(roll.node));
    let weight = |instance: &Instance| instance.morph_weights(bind.node)[bind.index as usize];
    assert_eq!(weight(&instance), 0.0);

    instance.set_expression(ExpressionPreset::Aa, 1.0);
    instance.set_look_at_target(Some(Vec3::new(-2.0, 1.4, 2.0)));
    let mut pose = instance.pose().clone();
    let source = roll.constraint.source();
    let mut local = pose.local(source);
    local.rotation *= Quat::from_rotation_x(0.6);
    pose.set_local(source, local);
    *instance.pose_mut() = pose;
    instance.refresh();
    assert_eq!(weight(&instance), bind.weight);
    assert_ne!(instance.world(eye), ahead);
    assert_ne!(instance.world(roll.node), rolled_at_rest);

    instance.clear_expressions();
    instance.set_look_at_target(None);
    instance.refresh();
    assert_eq!(weight(&instance), 0.0);
    assert_eq!(instance.world(eye), ahead);
}

#[test]
fn sample_avatar_writes_as_vrm0() {
    let model = avatar();
    let exported = export(&model, VrmLegacyExporter);
    assert!(has_warning(&exported.warnings, "baked"));
    assert!(has_warning(&exported.warnings, "node constraints"));
    assert!(has_warning(&exported.warnings, "sphere chains"));
    let again = import(exported.bytes);

    let (before, after) = (vrm(&model), vrm(&again));
    assert_eq!(after.version, VrmVersion::Legacy);
    assert_eq!(before.meta.name, after.meta.name);
    assert_eq!(before.meta.version, after.meta.version);
    assert_eq!(before.meta.authors, after.meta.authors);
    assert_eq!(before.meta.avatar_permission, after.meta.avatar_permission);
    assert_eq!(
        before.meta.allow_redistribution,
        after.meta.allow_redistribution
    );
    assert!(after.meta.thumbnail.is_some());
    assert_eq!(before.humanoid, after.humanoid);
    assert_eq!(before.first_person, after.first_person);
    assert!(after.constraints.is_empty());

    assert_eq!(before.expressions.len(), after.expressions.len());
    for expression in &before.expressions {
        let written = after
            .expression(&expression.name)
            .unwrap_or_else(|| panic!("expression {} is kept", expression.name));
        assert_eq!(expression.morph_binds.len(), written.morph_binds.len());
        for (one, other) in expression.morph_binds.iter().zip(&written.morph_binds) {
            assert_eq!((one.node, one.index), (other.node, other.index));
            assert!(close(one.weight, other.weight));
        }
        assert_eq!(
            expression.material_color_binds,
            written.material_color_binds
        );
        assert_eq!(expression.is_binary, written.is_binary);
    }

    let head = before.bone(HumanBone::Head).expect("a head");
    assert!(close_vec(
        world_point(&model, head, before.look_at.offset_from_head),
        world_point(&again, head, after.look_at.offset_from_head)
    ));
    assert_eq!(before.look_at.kind, after.look_at.kind);

    let (springs, written_springs) = (&before.spring_bone.springs, &after.spring_bone.springs);
    assert_eq!(springs.len(), written_springs.len());
    for (spring, written) in springs.iter().zip(written_springs) {
        let nodes = |spring: &rikka_vrm::Spring| {
            spring
                .joints
                .iter()
                .map(|joint| joint.node)
                .collect::<Vec<_>>()
        };
        assert_eq!(nodes(spring), nodes(written));
        let (head_joint, written_joint) = (spring.joints[0], written.joints[0]);
        assert!(close(head_joint.stiffness, written_joint.stiffness));
        assert!(close(head_joint.drag, written_joint.drag));
        assert!(close(head_joint.hit_radius, written_joint.hit_radius));
        assert!(close_vec(
            head_joint.gravity_direction,
            written_joint.gravity_direction
        ));
    }

    let written_colliders = &after.spring_bone.colliders;
    assert!(
        written_colliders
            .iter()
            .all(|collider| matches!(collider.shape, ColliderShape::Sphere { .. }))
    );
    let covered = |node, point: Vec3, radius: f32| {
        written_colliders.iter().any(|collider| {
            let ColliderShape::Sphere {
                offset,
                radius: written_radius,
            } = collider.shape
            else {
                return false;
            };
            collider.node == node
                && close(radius, written_radius)
                && close_vec(point, world_point(&again, node, offset))
        })
    };
    for collider in &before.spring_bone.colliders {
        match collider.shape {
            ColliderShape::Sphere { offset, radius } => {
                assert!(covered(
                    collider.node,
                    world_point(&model, collider.node, offset),
                    radius
                ));
            }
            ColliderShape::Capsule {
                offset,
                radius,
                tail,
            } => {
                assert!(covered(
                    collider.node,
                    world_point(&model, collider.node, offset),
                    radius
                ));
                assert!(covered(
                    collider.node,
                    world_point(&model, collider.node, tail),
                    radius
                ));
            }
        }
    }

    let (placed, written_placed) = (placed_vertices(&model), placed_vertices(&again));
    assert_eq!(placed.len(), written_placed.len());
    assert!(
        placed
            .iter()
            .zip(&written_placed)
            .all(|(one, other)| close_vec(*one, *other)),
        "the rest pose is kept while nodes lose rotation and scale"
    );
    assert!(again.nodes.iter().all(|node| {
        node.transform.rotation == Quat::IDENTITY && node.transform.scale == Vec3::ONE
    }));
    assert_materials_close(&model.materials, &again.materials);
}

#[test]
fn vrm1_survives_vrm0_and_back() {
    let original = avatar();
    let legacy_model = import(export(&original, VrmLegacyExporter).bytes);
    let again = import(export(&legacy_model, VrmExporter).bytes);

    let (through, back) = (vrm(&legacy_model), vrm(&again));
    assert_eq!(back.version, VrmVersion::V1);
    assert_eq!(through.meta, back.meta);
    assert_eq!(through.humanoid, back.humanoid);
    assert_eq!(through.first_person, back.first_person);
    assert_eq!(through.look_at, back.look_at);
    assert_eq!(through.expressions, back.expressions);
    assert_eq!(through.spring_bone, back.spring_bone);
    assert_eq!(legacy_model.materials, again.materials);

    let first = vrm(&original);
    assert_eq!(first.humanoid, back.humanoid);
    assert_eq!(first.first_person, back.first_person);
    assert_eq!(first.meta.name, back.meta.name);
    assert_eq!(first.expressions.len(), back.expressions.len());
}

#[test]
fn sample_avatar_export_follows_the_vrm0_schema() {
    schema::assert_export_follows(&avatar());
}

fn shapes() -> [ExtendedShape; 4] {
    [
        ExtendedShape::Sphere {
            offset: Vec3::new(0.0, 0.1, 0.0),
            radius: 0.5,
            inside: true,
        },
        ExtendedShape::Plane {
            offset: Vec3::new(0.0, -0.2, 0.0),
            normal: Vec3::Y,
        },
        ExtendedShape::Capsule {
            offset: Vec3::ZERO,
            radius: 0.3,
            tail: Vec3::new(0.0, 0.4, 0.0),
            inside: true,
        },
        ExtendedShape::Sphere {
            offset: Vec3::new(0.05, 0.0, 0.0),
            radius: 0.02,
            inside: false,
        },
    ]
}

fn extended_avatar() -> Model {
    let mut model = avatar();
    let mut extended = ExtendedColliders::default();
    let spring_bone = &mut model
        .extensions
        .get_mut::<Vrm>()
        .expect("a VRM")
        .spring_bone;
    for (index, shape) in shapes().into_iter().enumerate() {
        spring_bone.colliders[index].shape = shape.fallback();
        extended.colliders.push(ExtendedCollider {
            collider: index,
            shape,
        });
    }
    model.extensions.insert(extended);
    model
}

#[test]
fn extended_colliders_round_trip() {
    let model = extended_avatar();
    let exported = export(&model, VrmExporter);

    let gltf = document(&exported.bytes);
    assert!(
        gltf["extensionsUsed"]
            .as_array()
            .expect("used extensions")
            .contains(&serde_json::json!("VRMC_springBone_extended_collider"))
    );
    let colliders = &gltf["extensions"]["VRMC_springBone"]["colliders"];
    let extension = &colliders[1]["extensions"]["VRMC_springBone_extended_collider"];
    assert_eq!(extension["specVersion"], "1.0");
    assert_eq!(
        extension["shape"]["plane"]["normal"],
        serde_json::json!([0.0, 1.0, 0.0])
    );
    assert_eq!(colliders[1]["shape"]["sphere"]["radius"], 1000.0);
    assert_eq!(
        colliders[0]["shape"]["sphere"]["offset"],
        serde_json::json!([0.0, -10000.0, 0.0])
    );
    assert!(colliders[4].get("extensions").is_none());

    let again = import(exported.bytes);
    assert_eq!(
        again.extensions.get::<ExtendedColliders>(),
        model.extensions.get::<ExtendedColliders>()
    );
    assert_eq!(vrm(&again).spring_bone, vrm(&model).spring_bone);
}

#[test]
fn extended_colliders_fall_back_in_vrm0() {
    let model = extended_avatar();
    let exported = export(&model, VrmLegacyExporter);
    assert!(
        exported
            .warnings
            .iter()
            .any(|warning| warning.to_string().contains("fallback shapes"))
    );

    let again = import(exported.bytes);
    assert!(again.extensions.get::<ExtendedColliders>().is_none());
    let radii: Vec<f32> = vrm(&again)
        .spring_bone
        .colliders
        .iter()
        .filter_map(|collider| match collider.shape {
            ColliderShape::Sphere { radius, .. } => Some(radius),
            ColliderShape::Capsule { .. } => None,
        })
        .collect();
    assert!(
        radii
            .iter()
            .any(|radius| (radius - ExtendedShape::PLANE_FALLBACK_RADIUS).abs() < 0.1)
    );
}
