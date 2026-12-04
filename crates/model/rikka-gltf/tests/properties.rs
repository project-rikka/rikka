use rikka_model_core::glam::Vec3;
use rikka_model_core::{
    Animation, AnimationId, Channel, Curve, Export, ExportOptions, Import, Interpolation, Light,
    LightKind, Model, ModelBuilder, Node, NodeId, Property, PropertyChannel, PropertyTrack,
    PropertyValue, Switches, Track,
};
use serde_json::Value;

use crate::support::registry;

const LAMP: NodeId = NodeId(0);
const EMPTY: NodeId = NodeId(1);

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
        .intensity(120.0),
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
    let animation = AnimationId(0);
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
            PropertyTrack::LightIntensity(Curve::linear(vec![0.0, 1.0], vec![120.0, 30.0])),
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
            animation,
            target,
            track,
        }));
    builder.finish().expect("a valid animated model")
}

fn document(model: &Model) -> (Value, Model) {
    let exported = Export::new(model, registry())
        .options(ExportOptions::new().embed_resources(true))
        .to_bytes("animated.gltf")
        .expect("the model is written");
    assert!(exported.warnings.is_empty(), "{:?}", exported.warnings);
    let json: Value = serde_json::from_slice(&exported.bytes).expect("glTF JSON");
    let again = Import::named_bytes("animated.gltf", exported.bytes, registry())
        .run()
        .expect("the document reads back");
    (json, again)
}

fn pointed<'a>(json: &'a Value, pointer: &str) -> (&'a Value, &'a Value) {
    let animation = &json["animations"][0];
    let channel = animation["channels"]
        .as_array()
        .unwrap()
        .iter()
        .find(|channel| {
            channel["target"]["extensions"]["KHR_animation_pointer"]["pointer"] == pointer
        })
        .unwrap_or_else(|| panic!("a channel points at {pointer}"));
    assert_eq!(channel["target"]["path"], "pointer");
    assert!(
        channel["target"].get("node").is_none(),
        "pointer targets name no node"
    );
    let sampler = &animation["samplers"][channel["sampler"].as_u64().unwrap() as usize];
    let output = &json["accessors"][sampler["output"].as_u64().unwrap() as usize];
    (sampler, output)
}

#[test]
fn visibility_lights_and_properties_follow_the_extensions() {
    let (json, _) = document(&animated());
    let used: Vec<&str> = json["extensionsUsed"]
        .as_array()
        .unwrap()
        .iter()
        .filter_map(Value::as_str)
        .collect();
    for name in [
        "KHR_animation_pointer",
        "KHR_lights_punctual",
        "KHR_node_visibility",
    ] {
        assert!(used.contains(&name), "{name} is declared in {used:?}");
    }
    assert!(json.get("extensionsRequired").is_none());

    let emitter = &json["nodes"][EMPTY.index()];
    assert_eq!(
        emitter["extensions"]["KHR_node_visibility"]["visible"],
        false
    );
    assert_eq!(emitter["extras"]["rate"], 0.5);
    assert_eq!(emitter["extras"]["shape"], "stream");
    assert_eq!(emitter["extras"]["pouring"], false);

    let (sampler, output) = pointed(&json, "/nodes/1/extensions/KHR_node_visibility/visible");
    assert_eq!(sampler["interpolation"], "STEP");
    assert_eq!(output["componentType"], 5121);
    assert_eq!(output["type"], "SCALAR");
    assert_eq!(output.get("normalized"), None);

    let (_, color) = pointed(&json, "/extensions/KHR_lights_punctual/lights/0/color");
    assert_eq!(color["componentType"], 5126);
    assert_eq!(color["type"], "VEC3");
    for property in [
        "intensity",
        "range",
        "spot/innerConeAngle",
        "spot/outerConeAngle",
    ] {
        let pointer = format!("/extensions/KHR_lights_punctual/lights/0/{property}");
        let (_, output) = pointed(&json, &pointer);
        assert_eq!(output["type"], "SCALAR", "{property}");
        assert_eq!(output["componentType"], 5126, "{property}");
    }
    let lamp = &json["extensions"]["KHR_lights_punctual"]["lights"][0];
    assert_eq!(lamp["range"], 8.0, "the animated range is defined");
    assert!(lamp["spot"]["innerConeAngle"].is_number());

    let animated = json["animations"][0]["extras"]["properties"]
        .as_array()
        .expect("animated properties in the animation's extras");
    let rate = animated
        .iter()
        .find(|entry| entry["name"] == "rate")
        .expect("the rate curve");
    assert_eq!(rate["node"], 1);
    assert_eq!(rate["interpolation"], "LINEAR");
    assert_eq!(rate["values"], serde_json::json!([0.5, 1.5]));
    let pouring = animated
        .iter()
        .find(|entry| entry["name"] == "pouring")
        .expect("the pouring switches");
    assert_eq!(pouring["interpolation"], "STEP");
    assert_eq!(pouring["values"], serde_json::json!([false, true]));
}

#[test]
fn visibility_lights_and_properties_round_trip() {
    let model = animated();
    let (_, again) = document(&model);
    let emitter = again.node(EMPTY);
    assert!(emitter.hidden);
    let value = |name: &str| {
        emitter
            .properties
            .iter()
            .find(|property| property.name == name)
            .map(|property| property.value.clone())
    };
    assert_eq!(value("rate"), Some(PropertyValue::Number(0.5)));
    assert_eq!(value("shape"), Some(PropertyValue::Text("stream".into())));
    assert_eq!(value("pouring"), Some(PropertyValue::Flag(false)));
    assert!(!again.node(LAMP).hidden);

    assert_eq!(again.animations.len(), 1);
    assert_eq!(again.property_channels.len(), model.property_channels.len());
    for (written, read) in model.property_channels.iter().zip(&again.property_channels) {
        assert_eq!(written.target, read.target);
        match (&written.track, &read.track) {
            (PropertyTrack::Visibility(one), PropertyTrack::Visibility(two)) => {
                assert_eq!(one, two)
            }
            (PropertyTrack::LightColor(one), PropertyTrack::LightColor(two)) => {
                assert_eq!(one.times, two.times);
                assert_eq!(one.values, two.values);
            }
            (PropertyTrack::LightIntensity(one), PropertyTrack::LightIntensity(two))
            | (PropertyTrack::LightRange(one), PropertyTrack::LightRange(two))
            | (PropertyTrack::SpotInnerAngle(one), PropertyTrack::SpotInnerAngle(two))
            | (PropertyTrack::SpotOuterAngle(one), PropertyTrack::SpotOuterAngle(two)) => {
                assert_eq!(one.times, two.times);
                assert_eq!(one.values, two.values);
            }
            (
                PropertyTrack::Number { name, curve },
                PropertyTrack::Number {
                    name: again,
                    curve: read,
                },
            ) => {
                assert_eq!(name, again);
                assert_eq!(curve.values, read.values);
                assert_eq!(read.interpolation, Interpolation::Linear);
            }
            (
                PropertyTrack::Flag { name, switches },
                PropertyTrack::Flag {
                    name: again,
                    switches: read,
                },
            ) => {
                assert_eq!(name, again);
                assert_eq!(switches, read);
            }
            (one, two) => panic!("{one:?} came back as {two:?}"),
        }
    }
    assert_eq!(again.animation_duration(AnimationId(0)), 1.0);
}
