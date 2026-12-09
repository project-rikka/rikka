use std::sync::Arc;

use animator_look::{GraphRef, Look, LookKey, LookValue, Plans, SocketKey, Target, shared_library};
use animator_motion_export::{
    Error, LookSource, MotionFormat, Options, Piece, Reason, bake, export,
};
use rikka_model::glam::Vec3;
use rikka_model::mmd::{FRAMES_PER_SECOND, Vmd, VmdCurve};
use rikka_model::{Curve, ImportOptions, LightKind, Model, PropertyTrack};
use rikka_renderer_3d::{LUX_PER_UNIT, Light as Lamp, LightKind as LampKind};
use rikka_shader_graph::{Builder, GraphKind, NodeKind, Scope, SocketRef};

use crate::support::{assert_near, written};

const MMD_LIGHT: f32 = 154.0 / 255.0;
const CLOSE: f32 = 1e-3;

fn stage_lit() -> Piece {
    Piece::Look {
        look: Box::new(LookSource {
            look: Arc::new(Look::default()),
            camera: None,
            eye: Vec3::new(0.0, 1.0, 3.0),
            focus: None,
        }),
        figures: Vec::new(),
    }
}

const SPOT: f32 = 2.0;
const WORLD_ANCHOR: f32 = 1.0;
const KEYED_FRAMES: [u32; 5] = [0, 7, 15, 22, 30];

fn keyed_spot() -> Look {
    let library = shared_library();
    let mut builder = Builder::new(GraphKind::World, library);
    let output = builder.node(NodeKind::Output);
    let light = builder.external("world.light", []);
    builder.set(light, "kind", SPOT);
    builder.set(light, "anchor", WORLD_ANCHOR);
    let produced = library.get("world.light").expect("a light node").outputs[0].name;
    let wire = builder.out(light, produced);
    builder.set(output, "lights", wire);
    let mut look = Look {
        world: Arc::new(builder.finish().expect("a world with a spot light")),
        ..Look::default()
    };
    let keys = [
        (
            "color",
            LookValue::Vec3([1.0, 0.5, 0.25]),
            LookValue::Vec3([0.25, 0.5, 1.0]),
        ),
        ("intensity", LookValue::Float(2.0), LookValue::Float(6.0)),
        ("inner", LookValue::Float(0.2), LookValue::Float(0.4)),
        ("outer", LookValue::Float(0.5), LookValue::Float(0.9)),
        ("range", LookValue::Float(4.0), LookValue::Float(9.0)),
    ];
    for (port, first, last) in keys {
        let target = Target::Socket(SocketKey::new(
            GraphRef::World,
            SocketRef::new(Scope::Main, light, port),
        ));
        for (frame, value) in [(0, first.clone()), (30, last)] {
            let edit = look.keys.inserting(LookKey {
                target: target.clone(),
                frame,
                value,
                curve: VmdCurve::LINEAR,
            });
            look.keys.apply(edit);
        }
    }
    look
}

fn lamp_at(look: &Look, frame: u32) -> Lamp {
    let evaluated = Plans::default()
        .evaluate(
            look,
            shared_library(),
            frame as f32,
            frame as f32 / FRAMES_PER_SECOND,
        )
        .expect("the look evaluates");
    evaluated.world.lights[0]
        .light(Vec3::ZERO, Vec3::Z)
        .expect("a spot light")
}

fn sampled(model: &Model, wanted: fn(&PropertyTrack) -> Option<&Curve<f32>>, time: f32) -> f32 {
    model
        .property_channels
        .iter()
        .find_map(|channel| wanted(&channel.track))
        .expect("the animated light property came back")
        .sample(time)
        .expect("a sample")
}

fn assert_close(want: f32, got: f32, what: &str) {
    assert!(
        (want - got).abs() <= CLOSE * want.abs().max(1.0),
        "{what}: {got} strays from {want}"
    );
}

#[test]
fn keyed_spot_light_changes_reach_gltf_and_fbx() {
    let look = keyed_spot();
    let piece = Piece::Look {
        look: Box::new(LookSource {
            look: Arc::new(look.clone()),
            camera: None,
            eye: Vec3::Z,
            focus: None,
        }),
        figures: Vec::new(),
    };
    let folder = tempfile::tempdir().unwrap();
    for format in [MotionFormat::Glb, MotionFormat::Fbx] {
        let reread = written(&piece, format, folder.path(), "spot");
        let scale = match format {
            MotionFormat::Glb => LUX_PER_UNIT,
            _ => 1.0,
        };
        for frame in KEYED_FRAMES {
            let lamp = lamp_at(&look, frame);
            let LampKind::Spot {
                range,
                inner_angle,
                outer_angle,
                ..
            } = lamp.kind
            else {
                panic!("the keyed light is a spot");
            };
            let time = frame as f32 / FRAMES_PER_SECOND;
            let what = |property: &str| format!("{} {property} at frame {frame}", format.name());
            let color = reread
                .property_channels
                .iter()
                .find_map(|channel| match &channel.track {
                    PropertyTrack::LightColor(curve) => curve.sample(time),
                    _ => None,
                })
                .expect("the light colour is animated");
            assert_near(lamp.color, color, &what("colour"));
            let intensity = sampled(
                &reread,
                |track| match track {
                    PropertyTrack::LightIntensity(curve) => Some(curve),
                    _ => None,
                },
                time,
            );
            assert_close(lamp.intensity * scale, intensity, &what("intensity"));
            let inner = sampled(
                &reread,
                |track| match track {
                    PropertyTrack::SpotInnerAngle(curve) => Some(curve),
                    _ => None,
                },
                time,
            );
            assert_close(inner_angle, inner, &what("inner cone"));
            let outer = sampled(
                &reread,
                |track| match track {
                    PropertyTrack::SpotOuterAngle(curve) => Some(curve),
                    _ => None,
                },
                time,
            );
            assert_close(outer_angle, outer, &what("outer cone"));
            let reach = sampled(
                &reread,
                |track| match track {
                    PropertyTrack::LightRange(curve) => Some(curve),
                    _ => None,
                },
                time,
            );
            assert_close(range, reach, &what("range"));
        }
    }
}

fn shining(model: &Model) -> (usize, Vec3) {
    let node = model
        .nodes
        .iter()
        .position(|node| node.light.is_some())
        .expect("a light node");
    let toward = model.world_transforms()[node].transform_vector3(Vec3::NEG_Z);
    (node, toward.normalize())
}

#[test]
fn stage_light_reaches_gltf_fbx_and_vmd() {
    let look = Look::default();
    let sun = Plans::default()
        .evaluate(&look, shared_library(), 0.0, 0.0)
        .expect("the default look evaluates")
        .world
        .sunlight()
        .expect("the default look has a stage light");
    let strength = sun.color.max_element();
    let toward = sun.toward.normalize();
    let folder = tempfile::tempdir().unwrap();

    let glb = written(&stage_lit(), MotionFormat::Glb, folder.path(), "look");
    assert_eq!(glb.lights.len(), 1);
    let light = &glb.lights[0];
    assert_eq!(light.name, "Stage Light");
    assert_eq!(light.kind, LightKind::Directional);
    assert!(
        (light.intensity - strength * LUX_PER_UNIT).abs() < strength * LUX_PER_UNIT * CLOSE,
        "{} lux",
        light.intensity
    );
    assert_near(sun.color / strength, light.color, "light colour");
    assert_near(toward, shining(&glb).1, "glTF light direction");

    let fbx = written(&stage_lit(), MotionFormat::Fbx, folder.path(), "look");
    assert!((fbx.lights[0].intensity - strength).abs() < CLOSE);
    assert_near(toward, shining(&fbx).1, "FBX light direction");

    let vmd = export(
        &stage_lit(),
        MotionFormat::Vmd,
        Options::default(),
        &folder.path().join("light"),
    )
    .unwrap();
    let motion = Vmd::read(&std::fs::read(vmd.path).unwrap(), &ImportOptions::default()).unwrap();
    let frame = motion.lights.first().expect("a light frame");
    assert_near(Vec3::splat(MMD_LIGHT), frame.color, "VMD light colour");
    assert_near(toward, frame.direction.normalize(), "VMD light direction");

    assert!(matches!(
        bake(&stage_lit(), MotionFormat::Bvh, Options::default()),
        Err(Error::Unsupported {
            reason: Reason::SkeletonOnly,
            ..
        })
    ));
}
