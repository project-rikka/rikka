use std::sync::Arc;

use animator_fluid::{Emitter, EmitterId, Shape};
use animator_look::Look;
use animator_motion::CameraMotion;
use animator_motion_export::{
    EmitterSource, FigureSource, LookSource, MotionFormat, Piece, SceneSource,
};
use animator_prop::{
    Anchor, Board, BuiltinModel, Holder, PropKey, PropKind, PropMotion, PropSetting,
};
use animator_wind::WindMotion;
use rikka_model::glam::{Mat4, Vec3};
use rikka_model::mmd::{FRAMES_PER_SECOND, VmdCameraFrame, VmdCameraInterpolation, VmdCurve};
use rikka_model::{AnimationId, Model, PropertyTrack};

use crate::support::{
    COMPARED_FRAMES, LAST_FRAME, WRIST, assert_near, bone_world, figure, hat_model, playing, prop,
    world_of, written,
};

const HAT: &str = "Hat";

fn worn() -> PropMotion {
    let mut motion = PropMotion::default();
    motion.levels.x = 0.1;
    motion.levels.yaw = 30.0;
    motion.anchor = Some(Holder::Figure(Anchor {
        figure: "miku".into(),
        bone: WRIST.into(),
    }));
    motion
}

fn brim() -> Mat4 {
    Mat4::from_translation(Vec3::Y * 0.1)
}

fn parent_name(model: &Model, name: &str) -> Option<String> {
    let node = model.find_node(name)?;
    let parent = model.node(node).parent?;
    Some(model.node(parent).name.clone())
}

#[test]
fn accessory_alone_bakes_its_moving_bone_into_world_space() {
    let figure = figure(true);
    let hat = prop(HAT, PropKind::Accessory, hat_model(), worn());
    let placement = hat.motion.levels.transform();
    let piece = Piece::Prop {
        prop: Box::new(hat),
        figures: vec![FigureSource::of(&figure)],
        items: Vec::new(),
    };
    let folder = tempfile::tempdir().unwrap();
    for format in [MotionFormat::Glb, MotionFormat::Fbx, MotionFormat::Bvh] {
        let reread = written(&piece, format, folder.path(), "hat");
        for frame in COMPARED_FRAMES {
            let expected = bone_world(&figure, WRIST, frame) * placement;
            let instance = playing(reread.clone(), frame);
            let crown = world_of(&instance, "crown");
            let what = format!("{} crown at frame {frame}", format.name());
            assert_near(expected.w_axis.truncate(), crown.w_axis.truncate(), &what);
            assert_near(
                expected.transform_vector3(Vec3::Z),
                crown.transform_vector3(Vec3::Z),
                &what,
            );
        }
    }
}

#[test]
fn an_item_held_by_another_item_follows_its_holder() {
    let figure = figure(true);
    let hat = prop(HAT, PropKind::Accessory, hat_model(), worn());
    let mut held = PropMotion::default();
    held.levels.y = 0.25;
    held.levels.pitch = 15.0;
    held.anchor = Some(Holder::item(HAT, Some("crown".to_owned())));
    let board = BuiltinModel::Board(Board::default()).model();
    let badge = prop("Badge", PropKind::Accessory, board, held);
    let crown =
        hat.model.world_transforms()[hat.model.find_node("crown").expect("a crown").index()];
    let expected_local = hat.motion.levels.transform() * crown * badge.motion.levels.transform();
    let piece = Piece::Prop {
        prop: Box::new(badge),
        figures: vec![FigureSource::of(&figure)],
        items: vec![hat],
    };
    let folder = tempfile::tempdir().unwrap();
    let reread = written(&piece, MotionFormat::Glb, folder.path(), "badge");
    for frame in COMPARED_FRAMES {
        let expected = bone_world(&figure, WRIST, frame) * expected_local;
        let instance = playing(reread.clone(), frame);
        let placed = world_of(&instance, "Badge");
        let what = format!("badge at frame {frame}");
        assert_near(expected.w_axis.truncate(), placed.w_axis.truncate(), &what);
        assert_near(
            expected.transform_vector3(Vec3::Z),
            placed.transform_vector3(Vec3::Z),
            &what,
        );
    }
}

#[test]
fn prop_visibility_keys_reach_gltf_and_fbx() {
    let mut motion = PropMotion::default();
    for (frame, value) in [(0, 1.0), (10, 0.0)] {
        motion.tracks_mut().insert(PropKey {
            setting: PropSetting::Visible,
            frame,
            value,
            curve: VmdCurve::LINEAR,
        });
    }
    let set = prop("Set", PropKind::Stage, hat_model(), motion);
    let piece = Piece::Prop {
        prop: Box::new(set),
        figures: Vec::new(),
        items: Vec::new(),
    };
    let folder = tempfile::tempdir().unwrap();
    for format in [MotionFormat::Glb, MotionFormat::Fbx] {
        let reread = written(&piece, format, folder.path(), "set");
        let wrapper = reread.find_node("Set").expect("the wrapper node");
        let switches = reread
            .property_channels
            .iter()
            .find_map(|channel| match &channel.track {
                PropertyTrack::Visibility(switches) if channel.target == wrapper => Some(switches),
                _ => None,
            })
            .unwrap_or_else(|| panic!("{} keeps the visibility keys", format.name()));
        assert_eq!(switches.at(0.0), Some(true));
        assert_eq!(switches.at(11.0 / FRAMES_PER_SECOND), Some(false));
    }
}

#[test]
fn scene_holds_every_subject_with_accessories_under_their_bones() {
    let figure = figure(true);
    let hat = prop(HAT, PropKind::Accessory, hat_model(), worn());
    let placement = hat.motion.levels.transform();
    let key = |frame: u32, target: Vec3| VmdCameraFrame {
        frame,
        distance: -4.0,
        target,
        rotation: Vec3::ZERO,
        interpolation: VmdCameraInterpolation::default(),
        angle: 30,
        perspective: true,
    };
    let camera: CameraMotion = [key(0, Vec3::ZERO), key(30, Vec3::Y)].into_iter().collect();
    let mut wind = WindMotion::default();
    wind.levels.speed = 3.0;
    let scene = SceneSource {
        name: "Show".into(),
        figures: vec![FigureSource::of(&figure)],
        camera: Some(Arc::new(camera)),
        props: vec![hat],
        look: LookSource {
            look: Arc::new(Look::default()),
            camera: None,
            eye: Vec3::new(0.0, 1.0, 3.0),
            focus: None,
        },
        emitters: vec![EmitterSource {
            emitter: Arc::new(Emitter::new(EmitterId(0), "Pour", Shape::Stream)),
            gravity: Vec3::new(0.0, -9.81, 0.0),
        }],
        wind: Arc::new(wind),
        last_frame: LAST_FRAME,
    };
    let folder = tempfile::tempdir().unwrap();
    for format in [MotionFormat::Glb, MotionFormat::Fbx] {
        let reread = written(
            &Piece::Scene(Box::new(scene.clone())),
            format,
            folder.path(),
            "show",
        );
        for name in [
            "miku",
            "Camera",
            HAT,
            "Lights",
            "Stage Light",
            "Liquids",
            "Pour",
            "Pour Target",
            "Wind",
        ] {
            assert!(
                reread.find_node(name).is_some(),
                "{} holds {name}",
                format.name()
            );
        }
        assert_eq!(parent_name(&reread, HAT).as_deref(), Some(WRIST));
        assert_eq!(parent_name(&reread, "Pour").as_deref(), Some("Liquids"));
        assert_eq!(reread.animations.len(), 1);
        let duration = reread.animation_duration(AnimationId(0));
        assert!(
            (duration - LAST_FRAME as f32 / FRAMES_PER_SECOND).abs() < 1e-3,
            "{} spans {duration} s",
            format.name()
        );
        for frame in COMPARED_FRAMES {
            let expected = bone_world(&figure, WRIST, frame) * placement * brim();
            let instance = playing(reread.clone(), frame);
            assert_near(
                expected.w_axis.truncate(),
                world_of(&instance, "brim").w_axis.truncate(),
                &format!("{} brim at frame {frame}", format.name()),
            );
        }
    }
}
