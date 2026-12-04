use rikka_model_core::glam::{Quat, Vec3};
use rikka_model_core::{Animation, Channel, Curve, ModelBuilder, Node, Track};

use crate::support::{assert_close_vec, node, posed, read, write};

struct Order {
    channels: &'static str,
    values: &'static str,
    images: [Vec3; 3],
}

const ORDERS: &[Order] = &[
    Order {
        channels: "Zrotation Xrotation Yrotation",
        values: "90 90 0",
        images: [Vec3::Y, Vec3::Z, Vec3::X],
    },
    Order {
        channels: "Xrotation Yrotation Zrotation",
        values: "90 0 90",
        images: [Vec3::Z, Vec3::NEG_X, Vec3::NEG_Y],
    },
    Order {
        channels: "Yrotation Xrotation Zrotation",
        values: "90 90 0",
        images: [Vec3::NEG_Z, Vec3::X, Vec3::NEG_Y],
    },
    Order {
        channels: "Yrotation Zrotation",
        values: "90 90",
        images: [Vec3::Y, Vec3::Z, Vec3::X],
    },
];

#[test]
fn rotation_channels_compose_in_listed_order() {
    for order in ORDERS {
        let count = order.channels.split_whitespace().count();
        let text = format!(
            "HIERARCHY\nROOT Joint\n{{\n\tOFFSET 0 0 0\n\tCHANNELS {count} {}\n}}\nMOTION\nFrames: 1\nFrame Time: 0.1\n{}\n",
            order.channels, order.values
        );
        let model = read(text.into_bytes()).expect("the motion is read");
        let rotation = posed(&model, 0.0).local(node(&model, "Joint")).rotation;
        for (axis, image) in [Vec3::X, Vec3::Y, Vec3::Z].into_iter().zip(order.images) {
            assert_close_vec(
                rotation * axis,
                image,
                &format!("{} turns {axis}", order.channels),
            );
        }
    }
}

#[test]
fn writer_stores_rotations_as_zxy_degrees() {
    let mut builder = ModelBuilder::new();
    let joint = builder.add_node(Node::new("Joint"));
    let turned = Quat::from_rotation_z(30f32.to_radians())
        * Quat::from_rotation_x(45f32.to_radians())
        * Quat::from_rotation_y(60f32.to_radians());
    builder.add_animation(Animation {
        name: "turn".to_owned(),
        channels: vec![Channel {
            target: joint,
            track: Track::Rotation(Curve::linear(vec![0.0], vec![turned])),
        }],
    });
    let model = builder.finish().expect("a valid model");
    let text = String::from_utf8(write(&model).bytes).expect("BVH is text");
    assert!(
        text.contains("CHANNELS 6 Xposition Yposition Zposition Zrotation Xrotation Yrotation"),
        "{text}"
    );
    let values: Vec<f32> = text
        .lines()
        .last()
        .expect("a frame")
        .split_whitespace()
        .map(|value| value.parse().expect("a number"))
        .collect();
    let expected = [0.0, 0.0, 0.0, 30.0, 45.0, 60.0];
    assert_eq!(values.len(), expected.len(), "{text}");
    for (value, expected) in values.iter().zip(expected) {
        assert!((value - expected).abs() < 1e-3, "{values:?}");
    }
}
