use rikka_model_core::glam::{Quat, Vec3};
use rikka_model_core::{ImportOptions, Track};

use crate::support::{assert_close_turn, assert_close_vec, data, node, posed, read, read_with};

const WALK_FRAME_TIME: f32 = 0.033_333_3;

struct Expected {
    joint: &'static str,
    frame: usize,
    translation: Option<Vec3>,
    rotation: Quat,
}

#[test]
fn hierarchy_end_sites_and_offsets_become_nodes() {
    let model = read(data("walk.bvh")).expect("the motion is read");
    let names: Vec<&str> = model.nodes.iter().map(|node| node.name.as_str()).collect();
    assert_eq!(
        names,
        [
            "Hips",
            "Spine",
            "Head",
            "Head_end",
            "LeftUpLeg",
            "LeftUpLeg_end"
        ]
    );
    assert_eq!(model.roots, [node(&model, "Hips")]);
    assert_eq!(
        model.node(node(&model, "Head_end")).parent,
        Some(node(&model, "Head"))
    );
    assert_close_vec(
        model.node(node(&model, "LeftUpLeg")).transform.translation,
        Vec3::new(0.09, -0.05, 0.0),
        "centimetres become metres",
    );
    assert!(model.skins.is_empty() && model.meshes.is_empty());

    let animation = &model.animations[0];
    assert!((animation.duration() - 2.0 * WALK_FRAME_TIME).abs() < 1e-6);
    let ends: Vec<_> = animation
        .channels
        .iter()
        .filter(|channel| model.node(channel.target).name.ends_with("_end"))
        .collect();
    assert!(ends.is_empty(), "end sites carry no channels");

    let kept = read_with(
        data("walk.bvh"),
        ImportOptions::new().normalize_units(false),
    )
    .expect("the motion is read in file units");
    assert_close_vec(
        kept.node(node(&kept, "Head_end")).transform.translation,
        Vec3::new(0.0, 15.0, 0.0),
        "file units are kept",
    );
    assert_eq!(kept.metadata.unit_scale, 0.01);
}

#[test]
fn channels_follow_their_declared_order() {
    let degrees = |angle: f32| angle.to_radians();
    let cases = [
        (
            "walk.bvh",
            WALK_FRAME_TIME,
            vec![
                Expected {
                    joint: "Hips",
                    frame: 1,
                    translation: Some(Vec3::new(0.1, 0.91, -0.05)),
                    rotation: Quat::from_rotation_z(degrees(90.0)),
                },
                Expected {
                    joint: "Spine",
                    frame: 1,
                    translation: None,
                    rotation: Quat::from_rotation_x(degrees(45.0)),
                },
                Expected {
                    joint: "Head",
                    frame: 1,
                    translation: None,
                    rotation: Quat::from_rotation_y(degrees(30.0)),
                },
                Expected {
                    joint: "LeftUpLeg",
                    frame: 1,
                    translation: None,
                    rotation: Quat::from_rotation_z(degrees(15.0)),
                },
                Expected {
                    joint: "Hips",
                    frame: 2,
                    translation: Some(Vec3::new(0.2, 0.92, -0.1)),
                    rotation: Quat::from_rotation_x(degrees(90.0)),
                },
                Expected {
                    joint: "LeftUpLeg",
                    frame: 2,
                    translation: None,
                    rotation: Quat::from_rotation_y(degrees(-90.0)),
                },
            ],
        ),
        (
            "orders.bvh",
            0.04,
            vec![
                Expected {
                    joint: "Base",
                    frame: 0,
                    translation: Some(Vec3::new(0.01, 0.02, 0.03)),
                    rotation: Quat::IDENTITY,
                },
                Expected {
                    joint: "Base",
                    frame: 1,
                    translation: Some(Vec3::new(0.04, 0.05, 0.06)),
                    rotation: Quat::from_rotation_x(degrees(90.0)),
                },
                Expected {
                    joint: "Arm",
                    frame: 1,
                    translation: None,
                    rotation: Quat::from_rotation_x(degrees(90.0)),
                },
                Expected {
                    joint: "Prop",
                    frame: 0,
                    translation: Some(Vec3::new(0.0, 0.07, 0.0)),
                    rotation: Quat::IDENTITY,
                },
                Expected {
                    joint: "Prop",
                    frame: 1,
                    translation: Some(Vec3::new(0.09, 0.08, 0.0)),
                    rotation: Quat::from_rotation_z(degrees(90.0)),
                },
            ],
        ),
    ];
    for (file, frame_time, expected) in cases {
        let model = read(data(file)).expect("the motion is read");
        for case in expected {
            let pose = posed(&model, case.frame as f32 * frame_time);
            let local = pose.local(node(&model, case.joint));
            let what = format!("{file} {} frame {}", case.joint, case.frame);
            assert_close_turn(local.rotation, case.rotation, &what);
            if let Some(translation) = case.translation {
                assert_close_vec(local.translation, translation, &what);
            }
        }
    }

    let orders = read(data("orders.bvh")).expect("the motion is read");
    assert_eq!(orders.roots.len(), 2);
    let hand = node(&orders, "Hand");
    assert!(
        orders.animations[0]
            .channels
            .iter()
            .all(|channel| channel.target != hand),
        "a joint without channels is not animated"
    );
    let prop = node(&orders, "Prop");
    let tracks: Vec<&str> = orders.animations[0]
        .channels
        .iter()
        .filter(|channel| channel.target == prop)
        .map(|channel| match channel.track {
            Track::Translation(_) => "translation",
            Track::Rotation(_) => "rotation",
            Track::Scale(_) => "scale",
            Track::Weights(_) => "weights",
        })
        .collect();
    assert_eq!(tracks, ["translation", "rotation"]);
}
