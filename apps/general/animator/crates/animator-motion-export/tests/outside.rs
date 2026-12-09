use std::sync::Arc;

use animator_cast::{Eye, Figure, Shot, TakePlayback};
use animator_motion::{
    CameraMotion, FollowKey, OutsideParent, OutsideParentKey, ParentSubject, Take,
};
use animator_motion_export::{FigureSource, MotionFormat, Piece};
use animator_prop::Anchor;
use rikka_model::glam::Vec3;
use rikka_model::mmd::{FRAMES_PER_SECOND, Vmd, VmdCameraFrame, VmdCameraInterpolation};
use rikka_model::{ImportOptions, Instance};
use rikka_physics_tailor::ClothSettings;

use crate::support::{
    COMPARED_FRAMES, LAST_FRAME, NEAR, WRIST, bone_world, figure, miku, playing, world_of, written,
};

const HEAD: &str = "頭";
const CENTER: &str = "センター";

fn dancer() -> Figure {
    let mut dancer = figure(false);
    dancer.name = "dancer".into();
    dancer
}

fn anchor(bone: &str) -> Anchor {
    Anchor {
        figure: "dancer".into(),
        bone: bone.into(),
    }
}

fn riding() -> Figure {
    let mut rider = Figure::load("rider".into(), miku(), None, ClothSettings::new(), None).figure;
    rider.body = None;
    let take = Arc::new(Take {
        outside_parents: [OutsideParentKey {
            subject: ParentSubject::Root,
            frame: 0,
            parent: OutsideParent::Bone(anchor(WRIST)),
        }]
        .into_iter()
        .collect(),
        ..Take::default()
    });
    rider.playback = Some(Arc::new(TakePlayback::bind(
        &rider.model,
        &take,
        rider.performer(),
        &Eye::default(),
    )));
    rider.take = take;
    rider
}

#[test]
fn a_figure_on_an_outside_parent_exports_riding_it() {
    let dancer = dancer();
    let rider = riding();
    let piece = Piece::Figure {
        figure: Box::new(FigureSource::of(&rider)),
        figures: vec![FigureSource::of(&dancer)],
    };
    let folder = tempfile::tempdir().unwrap();
    let model = written(&piece, MotionFormat::Glb, folder.path(), "rider");
    let center = rider.skeleton.named(CENTER).expect("a center bone").node;
    let rest = rider.skeleton.rest_world(center);
    for frame in COMPARED_FRAMES {
        let expected = (bone_world(&dancer, WRIST, frame) * rest).w_axis.truncate();
        let got = world_of(&playing(model.clone(), frame), CENTER)
            .w_axis
            .truncate();
        assert!(
            expected.distance(got) < NEAR,
            "frame {frame}: {got} strays from {expected}"
        );
    }
}

fn following() -> CameraMotion {
    let mut motion: CameraMotion = [VmdCameraFrame {
        frame: 0,
        distance: -1.0,
        target: Vec3::ZERO,
        rotation: Vec3::ZERO,
        interpolation: VmdCameraInterpolation::default(),
        angle: 30,
        perspective: true,
    }]
    .into_iter()
    .collect();
    motion.follows_mut().insert(FollowKey {
        frame: 0,
        anchor: Some(anchor(HEAD)),
    });
    motion
}

#[test]
fn a_following_camera_exports_on_its_bone() {
    let dancer = dancer();
    let piece = Piece::Camera {
        camera: Arc::new(following()),
        figures: vec![FigureSource::of(&dancer)],
    };
    let folder = tempfile::tempdir().unwrap();
    let model = written(&piece, MotionFormat::Glb, folder.path(), "camera");
    let camera = model
        .nodes
        .iter()
        .position(|node| node.camera.is_some())
        .expect("a camera node");
    for frame in COMPARED_FRAMES {
        let head = bone_world(&dancer, HEAD, frame).w_axis.truncate();
        let instance: Instance = playing(model.clone(), frame);
        let eye = instance.worlds()[camera].w_axis.truncate();
        assert!(
            head.distance(eye) < NEAR,
            "frame {frame}: {eye} strays from {head}"
        );
    }

    let path = animator_motion_export::export(
        &piece,
        MotionFormat::Vmd,
        animator_motion_export::Options::default(),
        &folder.path().join("camera"),
    )
    .expect("the camera exports")
    .path;
    let reread = Vmd::read(&std::fs::read(path).unwrap(), &ImportOptions::default()).unwrap();
    assert_eq!(reread.cameras.len(), LAST_FRAME as usize + 1);
    let replayed: CameraMotion = reread.cameras.into_iter().collect();
    for frame in COMPARED_FRAMES {
        let head = bone_world(&dancer, HEAD, frame).w_axis.truncate();
        let pose = replayed
            .pose_at(frame as f32 / FRAMES_PER_SECOND)
            .expect("a baked key");
        let eye = Shot::from(pose).eye(None);
        assert!(
            head.distance(eye) < NEAR,
            "frame {frame}: {eye} strays from {head}"
        );
    }
}
