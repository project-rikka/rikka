use rikka_fbx::FbxExporter;
use rikka_model_core::glam::Vec3;
use rikka_model_core::{
    Animation, AnimationId, Channel, Curve, Light, LightKind, Model, ModelBuilder, Node, NodeId,
    Property, PropertyChannel, PropertyTrack, PropertyValue, Switches, Track,
};

use crate::support::{exported, read};

const LAMP: NodeId = NodeId(0);
const EMPTY: NodeId = NodeId(1);
const NEAR: f32 = 1e-4;

fn animated() -> Model {
    let mut builder = ModelBuilder::new();
    let light = builder.add_light(
        Light::new(
            "lamp",
            LightKind::Spot {
                range: 8.0,
                inner_angle: 0.2,
                outer_angle: 0.6,
            },
        )
        .color(Vec3::new(1.0, 0.5, 0.25))
        .intensity(2.0),
    );
    builder.add_node(Node::new("lamp").light(light));
    builder.add_node(
        Node::new("emitter")
            .hidden(true)
            .property(Property::new("rate", 0.5))
            .property(Property::new("shape", "stream"))
            .property(Property::new("pouring", false)),
    );
    builder.add_animation(Animation {
        name: "show".into(),
        channels: vec![Channel {
            target: EMPTY,
            track: Track::Translation(Curve::linear(vec![0.0, 1.0], vec![Vec3::ZERO, Vec3::Y])),
        }],
    });
    let tracks = [
        (
            EMPTY,
            PropertyTrack::Visibility(Switches {
                times: vec![0.0, 0.5],
                values: vec![false, true],
            }),
        ),
        (
            LAMP,
            PropertyTrack::LightColor(Curve::linear(
                vec![0.0, 1.0],
                vec![Vec3::new(1.0, 0.5, 0.25), Vec3::new(0.25, 0.5, 1.0)],
            )),
        ),
        (
            LAMP,
            PropertyTrack::LightIntensity(Curve::linear(vec![0.0, 1.0], vec![2.0, 0.5])),
        ),
        (
            LAMP,
            PropertyTrack::LightRange(Curve::linear(vec![0.0, 1.0], vec![8.0, 3.0])),
        ),
        (
            LAMP,
            PropertyTrack::SpotInnerAngle(Curve::linear(vec![0.0, 1.0], vec![0.2, 0.3])),
        ),
        (
            LAMP,
            PropertyTrack::SpotOuterAngle(Curve::linear(vec![0.0, 1.0], vec![0.6, 0.8])),
        ),
        (
            EMPTY,
            PropertyTrack::Number {
                name: "rate".into(),
                curve: Curve::linear(vec![0.0, 1.0], vec![0.5, 1.5]),
            },
        ),
        (
            EMPTY,
            PropertyTrack::Flag {
                name: "pouring".into(),
                switches: Switches {
                    times: vec![0.0, 0.25],
                    values: vec![false, true],
                },
            },
        ),
    ];
    builder
        .model_mut()
        .property_channels
        .extend(tracks.into_iter().map(|(target, track)| PropertyChannel {
            animation: AnimationId(0),
            target,
            track,
        }));
    builder.finish().expect("a valid animated model")
}

fn light_range(track: &PropertyTrack) -> Option<&Curve<f32>> {
    match track {
        PropertyTrack::LightRange(curve) => Some(curve),
        _ => None,
    }
}

fn inner_angle(track: &PropertyTrack) -> Option<&Curve<f32>> {
    match track {
        PropertyTrack::SpotInnerAngle(curve) => Some(curve),
        _ => None,
    }
}

fn outer_angle(track: &PropertyTrack) -> Option<&Curve<f32>> {
    match track {
        PropertyTrack::SpotOuterAngle(curve) => Some(curve),
        _ => None,
    }
}

fn track(model: &Model, wanted: impl Fn(&PropertyTrack) -> bool) -> (NodeId, &PropertyTrack) {
    let channel = model
        .property_channels
        .iter()
        .find(|channel| wanted(&channel.track))
        .expect("the property channel came back");
    (channel.target, &channel.track)
}

#[test]
fn visibility_lights_and_user_properties_round_trip() {
    let model = animated();
    for exporter in [FbxExporter::binary(), FbxExporter::text()] {
        let again = read("animated.fbx", exported(&model, exporter));
        let emitter = again.find_node("emitter").expect("the emitter node");
        let node = again.node(emitter);
        assert!(node.hidden);
        let value = |name: &str| {
            node.properties
                .iter()
                .find(|property| property.name == name)
                .map(|property| property.value.clone())
        };
        assert_eq!(value("rate"), Some(PropertyValue::Number(0.5)));
        assert_eq!(value("shape"), Some(PropertyValue::Text("stream".into())));
        assert_eq!(value("pouring"), Some(PropertyValue::Flag(false)));

        let (target, shown) = track(&again, |track| {
            matches!(track, PropertyTrack::Visibility(_))
        });
        assert_eq!(target, emitter);
        let PropertyTrack::Visibility(shown) = shown else {
            unreachable!()
        };
        assert_eq!(shown.at(0.0), Some(false));
        assert_eq!(shown.at(0.75), Some(true));

        let (holder, color) = track(&again, |track| {
            matches!(track, PropertyTrack::LightColor(_))
        });
        assert!(again.node(holder).light.is_some(), "color drives the light");
        let PropertyTrack::LightColor(color) = color else {
            unreachable!()
        };
        let halfway = color.sample(0.5).unwrap();
        assert!(
            halfway.distance(Vec3::new(0.625, 0.5, 0.625)) < NEAR,
            "{halfway}"
        );

        let (_, intensity) = track(&again, |track| {
            matches!(track, PropertyTrack::LightIntensity(_))
        });
        let PropertyTrack::LightIntensity(intensity) = intensity else {
            unreachable!()
        };
        assert!((intensity.sample(1.0).unwrap() - 0.5).abs() < NEAR);
        for (expected, wanted) in [
            (
                5.5,
                light_range as fn(&PropertyTrack) -> Option<&Curve<f32>>,
            ),
            (0.25, inner_angle),
            (0.7, outer_angle),
        ] {
            let (holder, track) = track(&again, |track| wanted(track).is_some());
            assert!(again.node(holder).light.is_some());
            let halfway = wanted(track).unwrap().sample(0.5).unwrap();
            assert!(
                (halfway - expected).abs() < NEAR,
                "{halfway} for {expected}"
            );
        }

        let (target, rate) = track(&again, |track| {
            matches!(track, PropertyTrack::Number { .. })
        });
        assert_eq!(target, emitter);
        let PropertyTrack::Number { name, curve } = rate else {
            unreachable!()
        };
        assert_eq!(name, "rate");
        assert!((curve.sample(0.5).unwrap() - 1.0).abs() < NEAR);

        let (_, pouring) = track(&again, |track| matches!(track, PropertyTrack::Flag { .. }));
        let PropertyTrack::Flag { name, switches } = pouring else {
            unreachable!()
        };
        assert_eq!(name, "pouring");
        assert_eq!(switches.at(0.1), Some(false));
        assert_eq!(switches.at(0.3), Some(true));
    }
}
