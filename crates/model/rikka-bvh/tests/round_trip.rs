use rikka_model_core::glam::{Quat, Vec3};
use rikka_model_core::{
    Animation, Camera, Channel, Curve, Mesh, Model, ModelBuilder, Node, Projection, Track,
    Transform, Warning,
};

use crate::support::{assert_close_turn, assert_close_vec, data, node, read, world, write};

const RATE: f32 = 24.0;

const KEYS: usize = 12;

fn joint_names(model: &Model) -> Vec<String> {
    model
        .nodes
        .iter()
        .map(|node| node.name.clone())
        .filter(|name| !name.ends_with("_end"))
        .collect()
}

fn assert_same_motion(before: &Model, after: &Model, times: &[f32], what: &str) {
    for &time in times {
        let (placed, replaced) = (world(before, time), world(after, time));
        for name in joint_names(after) {
            let (from, to) = (
                placed[node(before, &name).index()],
                replaced[node(after, &name).index()],
            );
            let what = format!("{what}: {name} at {time}");
            assert_close_vec(to.translation, from.translation, &what);
            assert_close_turn(to.rotation, from.rotation, &what);
        }
    }
}

#[test]
fn files_survive_writing_and_reading() {
    for (file, frame_time, frames) in [("walk.bvh", 0.033_333_3, 3), ("orders.bvh", 0.04, 2)] {
        let original = read(data(file)).expect("the motion is read");
        let written = write(&original);
        let again = read(written.bytes).expect("the written motion is read");
        assert_eq!(joint_names(&again), joint_names(&original), "{file}");
        assert_eq!(again.roots.len(), original.roots.len(), "{file}");
        for name in joint_names(&original) {
            assert_close_vec(
                again.node(node(&again, &name)).transform.translation,
                original.node(node(&original, &name)).transform.translation,
                &format!("{file}: offset of {name}"),
            );
        }
        let times: Vec<f32> = (0..frames).map(|frame| frame as f32 * frame_time).collect();
        assert_same_motion(&original, &again, &times, file);
    }
}

fn dancer() -> Model {
    let mut builder = ModelBuilder::new();
    let mut root = Node::new("Root").transform(Transform {
        translation: Vec3::new(0.0, 1.0, 0.0),
        rotation: Quat::from_rotation_y(0.4),
        scale: Vec3::ONE,
    });
    root.parent = None;
    let root = builder.add_node(root);
    let mut chain = vec![root];
    for (name, offset) in [
        ("Spine", Vec3::new(0.0, 0.2, 0.0)),
        ("Arm", Vec3::new(0.3, 0.1, 0.0)),
        ("Hand", Vec3::new(0.25, 0.0, 0.05)),
    ] {
        let mut joint = Node::new(name).transform(Transform {
            translation: offset,
            rotation: Quat::from_rotation_z(0.3),
            scale: Vec3::ONE,
        });
        joint.parent = chain.last().copied();
        chain.push(builder.add_node(joint));
    }
    let mut body = Mesh::new("Body");
    body.vertices.positions = vec![Vec3::ZERO, Vec3::X, Vec3::Y];
    body.indices = vec![0, 1, 2];
    let mesh = builder.add_mesh(body);
    builder.add_node(Node::new("Body").mesh(mesh));
    let camera = builder.add_camera(Camera {
        name: "Camera".to_owned(),
        projection: Projection::Perspective {
            y_fov: 0.8,
            aspect: None,
            near: 0.1,
            far: Some(100.0),
        },
    });
    builder.add_node(Node::new("Camera").camera(camera));

    let times: Vec<f32> = (0..KEYS).map(|key| key as f32 / RATE).collect();
    let turn = |key: usize, joint: usize| {
        let phase = key as f32 * 0.7 + joint as f32;
        Quat::from_euler(
            rikka_model_core::glam::EulerRot::XYZ,
            phase.sin() * 2.5,
            phase.cos() * 1.2,
            (phase * 0.5).sin() * 3.0,
        )
    };
    let mut channels = vec![Channel {
        target: root,
        track: Track::Translation(Curve::linear(
            times.clone(),
            (0..KEYS)
                .map(|key| Vec3::new(key as f32 * 0.05, 1.0 + (key as f32).sin() * 0.1, 0.0))
                .collect(),
        )),
    }];
    for (joint, &target) in chain.iter().enumerate() {
        channels.push(Channel {
            target,
            track: Track::Rotation(Curve::linear(
                times.clone(),
                (0..KEYS).map(|key| turn(key, joint)).collect(),
            )),
        });
    }
    builder.add_animation(Animation {
        name: "dance".to_owned(),
        channels,
    });
    builder.finish().expect("a valid model")
}

#[test]
fn motion_survives_writing_and_reading() {
    let original = dancer();
    let written = write(&original);
    let warned = |what: &str| {
        written
            .warnings
            .iter()
            .any(|warning| matches!(warning, Warning::Unsupported(text) if text.contains(what)))
    };
    assert!(warned("meshes"), "{:?}", written.warnings);
    assert!(warned("cameras"), "{:?}", written.warnings);

    let text = String::from_utf8(written.bytes.clone()).expect("BVH is text");
    assert!(text.contains(&format!("Frames: {KEYS}\n")), "{text}");
    assert!(text.contains(&format!("Frame Time: {}\n", 1.0 / f64::from(RATE))));
    assert!(!text.contains("Body") && !text.contains("Camera"));

    let again = read(written.bytes).expect("the written motion is read");
    assert_eq!(joint_names(&again), ["Root", "Spine", "Arm", "Hand"]);
    let times: Vec<f32> = (0..KEYS).map(|key| key as f32 / RATE).collect();
    assert_same_motion(&original, &again, &times, "dancer");
}

#[test]
fn irregular_keys_are_sampled_at_thirty_frames_per_second() {
    let mut builder = ModelBuilder::new();
    let joint = builder.add_node(Node::new("Joint"));
    builder.add_animation(Animation {
        name: "irregular".to_owned(),
        channels: vec![Channel {
            target: joint,
            track: Track::Rotation(Curve::linear(
                vec![0.0, 0.1, 0.25],
                vec![
                    Quat::IDENTITY,
                    Quat::from_rotation_x(0.5),
                    Quat::from_rotation_y(1.0),
                ],
            )),
        }],
    });
    let model = builder.finish().expect("a valid model");
    let text = String::from_utf8(write(&model).bytes).expect("BVH is text");
    assert!(text.contains("Frames: 9\n"), "{text}");
    assert!(
        text.contains(&format!("Frame Time: {}\n", 1.0 / 30.0)),
        "{text}"
    );

    let again = read(text.into_bytes()).expect("the written motion is read");
    let times: Vec<f32> = (0..9).map(|frame| frame as f32 / 30.0).collect();
    assert_same_motion(&model, &again, &times, "irregular");
}
