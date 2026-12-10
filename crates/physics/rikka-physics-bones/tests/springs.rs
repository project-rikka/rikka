use std::sync::Arc;

use rikka_model_core::glam::Vec3;
use rikka_model_core::{Model, ModelBuilder, NodeId};
use rikka_physics_bones::RigSource;
use rikka_vrm::{Collider, ColliderGroup, ColliderShape, Spring, SpringBone, SpringJoint, Vrm};

use crate::support::{Run, avatar, node, rig_of};

const LINK: f32 = 0.1;

struct Strand {
    model: Arc<Model>,
    joints: [NodeId; 3],
}

fn strand(colliders: Vec<Collider>, pull: Vec3) -> Strand {
    let mut builder = ModelBuilder::new();
    let root = builder.add_node(node("root", None, Vec3::new(0.0, 1.5, 0.0)));
    let first = builder.add_node(node("hair0", Some(root), Vec3::new(0.0, -LINK, 0.0)));
    let second = builder.add_node(node("hair1", Some(first), Vec3::new(0.0, -LINK, 0.0)));
    let tip = builder.add_node(node("hair2", Some(second), Vec3::new(0.0, -LINK, 0.0)));
    let mut model = builder.finish().expect("a strand is a model");
    let joint = |node| SpringJoint {
        node,
        hit_radius: 0.01,
        stiffness: 1.0,
        gravity_power: pull.length(),
        gravity_direction: pull.normalize_or(Vec3::NEG_Y),
        drag: 0.4,
    };
    let groups = match colliders.is_empty() {
        true => Vec::new(),
        false => vec![ColliderGroup {
            name: "head".to_owned(),
            colliders: (0..colliders.len()).collect(),
        }],
    };
    model.extensions.insert(Vrm {
        spring_bone: SpringBone {
            collider_groups: groups.clone(),
            colliders,
            springs: vec![Spring {
                name: "hair".to_owned(),
                joints: vec![joint(first), joint(second), joint(tip)],
                collider_groups: (0..groups.len()).collect(),
                center: None,
            }],
        },
        ..Vrm::default()
    });
    Strand {
        model: Arc::new(model),
        joints: [first, second, tip],
    }
}

#[test]
fn vrm_springs_make_the_rig() {
    let rig = rig_of(&avatar());
    assert_eq!(rig.source(), RigSource::VrmSprings);
    assert!(rig.counts().chains > 0, "{:?}", rig.counts());
    let rig = rig_of(&strand(Vec::new(), Vec3::ZERO).model);
    assert_eq!(rig.counts().joints, 2, "the last joint is only a tail");
}

#[test]
fn a_spring_chain_trails_a_moving_root_and_springs_back() {
    let strand = strand(Vec::new(), Vec3::ZERO);
    let mut run = Run::new(Arc::clone(&strand.model));
    run.steps(30);
    for tick in 1..=10 {
        run.move_to(Vec3::new(0.04 * tick as f32, 0.0, 0.0));
        run.step(&[]);
    }
    let tip = strand.joints[2];
    let trailing = run.animated(tip).x - run.shown(tip).x;
    assert!(trailing > 0.01, "the tip trails by {trailing}");
    run.steps(600);
    assert!(
        run.shown(tip).distance(run.animated(tip)) < 0.01,
        "the tip springs back to {}",
        run.shown(tip)
    );
}

#[test]
fn spring_tails_stay_out_of_colliders() {
    let center = Vec3::new(0.03, 1.3, 0.0);
    let radius = 0.05;
    let strand = strand(
        vec![Collider {
            node: NodeId(0),
            shape: ColliderShape::Sphere {
                offset: center - Vec3::new(0.0, 1.5, 0.0),
                radius,
            },
        }],
        Vec3::ZERO,
    );
    let mut run = Run::new(Arc::clone(&strand.model));
    run.steps(120);
    for joint in &strand.joints[1..] {
        let gap = run.shown(*joint).distance(center);
        assert!(
            gap >= radius + 0.01 - 1.0e-3,
            "joint sits {gap} from the collider"
        );
    }
}

#[test]
fn spring_gravity_follows_the_stage_gravity() {
    let pulled = |gravity: f32| {
        let strand = strand(Vec::new(), Vec3::new(2.0, 0.0, 0.0));
        let mut run = Run::new(Arc::clone(&strand.model));
        run.gravity *= gravity;
        run.steps(240);
        run.shown(strand.joints[2]).x
    };
    let (none, light, full) = (pulled(0.0), pulled(0.3), pulled(1.0));
    assert!(none.abs() < 1.0e-3, "no gravity pulls the tip to {none}");
    assert!(0.0 < light && light < full, "light {light}, full {full}");
}

#[test]
fn the_sample_avatar_swings_finitely() {
    let mut run = Run::new(avatar());
    for tick in 0..120 {
        run.move_to(Vec3::new((tick as f32 * 0.15).sin() * 0.2, 0.0, 0.0));
        run.step(&[]);
    }
    assert!(run.instance.is_driven());
    assert!(run.instance.worlds().iter().all(|world| world.is_finite()));
}
