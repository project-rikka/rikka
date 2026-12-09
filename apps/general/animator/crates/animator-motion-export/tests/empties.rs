use std::sync::Arc;

use animator_fluid::{Emitter, EmitterId, EmitterKey, EmitterSetting, EmitterValue, Pour, Shape};
use animator_motion_export::{EmitterSource, MotionFormat, Piece};
use animator_wind::{WindKey, WindMotion, WindSetting};
use rikka_model::glam::Vec3;
use rikka_model::mmd::{FRAMES_PER_SECOND, VmdCurve};
use rikka_model::{Model, PropertyTrack, PropertyValue};

use crate::support::{assert_near, playing, world_of, written};

const POUR_START: u32 = 6;
const NEAR: f32 = 1e-3;
const GRAVITY: Vec3 = Vec3::new(0.0, -9.81, 0.0);

fn property(model: &Model, node: &str, name: &str) -> Option<PropertyValue> {
    let node = model.node(model.find_node(node)?);
    node.properties
        .iter()
        .find(|property| property.name == name)
        .map(|property| property.value.clone())
}

fn track<'a>(model: &'a Model, name: &str) -> &'a PropertyTrack {
    model
        .property_channels
        .iter()
        .map(|channel| &channel.track)
        .find(|track| match track {
            PropertyTrack::Number { name: held, .. } | PropertyTrack::Flag { name: held, .. } => {
                held == name
            }
            _ => false,
        })
        .unwrap_or_else(|| panic!("an animated {name}"))
}

fn seconds(frame: u32) -> f32 {
    frame as f32 / FRAMES_PER_SECOND
}

#[test]
fn emitter_empty_carries_its_placement_and_settings() {
    let mut emitter = Emitter::new(EmitterId(0), "Pour", Shape::Stream);
    emitter.pour = Pour::new(POUR_START, 20);
    for (frame, rate) in [(0, 0.5), (30, 1.5)] {
        emitter.tracks_mut().insert(EmitterKey {
            setting: EmitterSetting::Rate,
            frame,
            value: EmitterValue::Number(rate),
            curve: VmdCurve::LINEAR,
        });
    }
    let emitter = Arc::new(emitter);
    let piece = Piece::Emitter {
        emitter: EmitterSource {
            emitter: Arc::clone(&emitter),
            gravity: GRAVITY,
        },
        figures: Vec::new(),
    };
    let folder = tempfile::tempdir().unwrap();
    for format in [MotionFormat::Glb, MotionFormat::Fbx] {
        let reread = written(&piece, format, folder.path(), "pour");
        assert_eq!(
            property(&reread, "Pour", "rikka_subject"),
            Some(PropertyValue::Text("liquid emitter".into()))
        );
        assert_eq!(
            property(&reread, "Pour", "shape"),
            Some(PropertyValue::Text("stream".into()))
        );
        let PropertyTrack::Number { curve, .. } = track(&reread, "rate") else {
            panic!("rate is a number");
        };
        let rate = curve.sample(seconds(15)).unwrap();
        assert!((rate - 1.0).abs() < NEAR, "{} rate {rate}", format.name());
        let PropertyTrack::Flag { switches, .. } = track(&reread, "pouring") else {
            panic!("pouring is a flag");
        };
        assert_eq!(switches.at(seconds(POUR_START - 1)), Some(false));
        assert_eq!(switches.at(seconds(POUR_START + 1)), Some(true));
        assert_eq!(switches.at(seconds(POUR_START + 21)), Some(false));

        let instance = playing(reread.clone(), 0);
        let launch = world_of(&instance, "Pour");
        assert_near(Emitter::LAUNCH, launch.w_axis.truncate(), "launch");
        assert_near(
            Emitter::TARGET,
            world_of(&instance, "Pour Target").w_axis.truncate(),
            "target",
        );
        let thrown = emitter
            .sample(0.0)
            .throw(Emitter::LAUNCH, Emitter::TARGET, GRAVITY)
            .velocity
            .normalize();
        assert_near(
            thrown,
            launch.transform_vector3(Vec3::NEG_Z),
            &format!("{} heading", format.name()),
        );
    }
}

#[test]
fn wind_empty_turns_with_the_wind() {
    let mut wind = WindMotion::default();
    wind.levels.speed = 4.0;
    for (frame, yaw) in [(0, 0.0), (30, 90.0)] {
        wind.tracks_mut().insert(WindKey {
            setting: WindSetting::Yaw,
            frame,
            value: yaw,
            curve: VmdCurve::LINEAR,
        });
    }
    let piece = Piece::Wind(Arc::new(wind.clone()));
    let folder = tempfile::tempdir().unwrap();
    for format in [MotionFormat::Glb, MotionFormat::Fbx] {
        let reread = written(&piece, format, folder.path(), "wind");
        assert_eq!(
            property(&reread, "Wind", "speed"),
            Some(PropertyValue::Number(4.0))
        );
        for frame in [0, 15, 30] {
            let instance = playing(reread.clone(), frame);
            let blows = world_of(&instance, "Wind").transform_vector3(Vec3::NEG_Z);
            let expected = wind.sample(frame as f32).direction;
            assert_near(
                expected,
                blows,
                &format!("{} wind at frame {frame}", format.name()),
            );
        }
        assert!(matches!(
            track(&reread, "yaw"),
            PropertyTrack::Number { .. }
        ));
    }
}
