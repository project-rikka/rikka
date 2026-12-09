use std::sync::Arc;

use animator_motion::CameraMotion;
use animator_motion_export::{Error, MotionFormat, Options, Piece, Reason, bake, export};
use rikka_model::glam::Vec3;
use rikka_model::mmd::{FRAMES_PER_SECOND, Vmd, VmdCameraFrame, VmdCameraInterpolation};
use rikka_model::{AnimationId, Import, ImportOptions, Instance, registry};

use crate::support::{
    COMPARED_FRAMES, NEAR, UPPER_BODY, assert_follows, figure, performed, piece, played,
};

#[test]
fn glb_skeleton_reimports_with_the_performed_bones() {
    let figure = figure(true);
    let folder = tempfile::tempdir().unwrap();
    let written = export(
        &piece(&figure),
        MotionFormat::Glb,
        Options::default(),
        &folder.path().join("dance"),
    )
    .expect("the figure exports");
    assert_eq!(written.path.extension().unwrap(), "glb");
    let reread = Import::open(&written.path, registry()).run().unwrap();
    assert!(
        reread.meshes.is_empty(),
        "the skeleton leaves the meshes out"
    );
    for frame in COMPARED_FRAMES {
        let expected = performed(&figure, frame);
        let names: Vec<&str> = expected.keys().map(String::as_str).collect();
        assert_follows(&expected, &played(reread.clone(), frame), &names);
    }
}

#[test]
fn vmd_of_a_pmx_figure_replays_on_the_figure() {
    let figure = figure(false);
    let folder = tempfile::tempdir().unwrap();
    let written = export(
        &piece(&figure),
        MotionFormat::Vmd,
        Options::default(),
        &folder.path().join("dance.vmd"),
    )
    .expect("the figure exports");
    let bytes = std::fs::read(&written.path).unwrap();
    let motion = Vmd::read(&bytes, &ImportOptions::default()).unwrap();
    assert!(!motion.bones.is_empty());
    let mut model = (*figure.model).clone();
    model.animations = vec![motion.animation(&model)];
    for frame in COMPARED_FRAMES {
        assert_follows(
            &performed(&figure, frame),
            &played(model.clone(), frame),
            &UPPER_BODY,
        );
    }
}

#[test]
fn refusals_name_what_is_missing() {
    let camera = Piece::Camera {
        camera: Arc::new(CameraMotion::default()),
        figures: Vec::new(),
    };
    assert!(matches!(
        bake(&camera, MotionFormat::Bvh, Options::default()),
        Err(Error::Unsupported {
            reason: Reason::SkeletonOnly,
            ..
        })
    ));
    assert!(matches!(
        bake(&camera, MotionFormat::Vmd, Options::default()),
        Err(Error::NoMotion)
    ));
    let mut still = figure(true);
    still.take = Arc::default();
    assert!(matches!(
        bake(&piece(&still), MotionFormat::Glb, Options::default()),
        Err(Error::NoMotion)
    ));
    let detail = figure(false);
    assert!(matches!(
        bake(&piece(&detail), MotionFormat::Vrma, Options::default()),
        Err(Error::Unsupported {
            reason: Reason::NeedsHumanoid,
            ..
        })
    ));
}

#[test]
fn camera_glb_follows_the_camera_motion() {
    let key = |frame: u32, target: Vec3| VmdCameraFrame {
        frame,
        distance: -4.0,
        target,
        rotation: Vec3::ZERO,
        interpolation: VmdCameraInterpolation::default(),
        angle: 30,
        perspective: true,
    };
    let motion: CameraMotion = [key(0, Vec3::ZERO), key(30, Vec3::new(1.0, 1.0, 0.0))]
        .into_iter()
        .collect();
    let folder = tempfile::tempdir().unwrap();
    let piece = Piece::Camera {
        camera: Arc::new(motion.clone()),
        figures: Vec::new(),
    };
    let vmd = export(
        &piece,
        MotionFormat::Vmd,
        Options::default(),
        &folder.path().join("lens"),
    )
    .unwrap();
    let reread = Vmd::read(&std::fs::read(vmd.path).unwrap(), &ImportOptions::default()).unwrap();
    assert_eq!(reread.cameras.len(), 2);

    let glb = export(
        &piece,
        MotionFormat::Glb,
        Options::default(),
        &folder.path().join("lens"),
    )
    .unwrap();
    let reread = Import::open(&glb.path, registry()).run().unwrap();
    let camera = reread
        .nodes
        .iter()
        .position(|node| node.camera.is_some())
        .expect("a camera node");
    for frame in [0, 15, 30] {
        let expected = motion
            .pose_at(frame as f32 / FRAMES_PER_SECOND)
            .unwrap()
            .eye();
        let mut instance = Instance::new(Arc::new(reread.clone()));
        instance.play(AnimationId(0));
        instance.seek(frame as f32 / FRAMES_PER_SECOND);
        let (_, _, eye) = instance.worlds()[camera].to_scale_rotation_translation();
        assert!(
            eye.distance(expected) < NEAR,
            "frame {frame}: {eye} strays from {expected}"
        );
    }
}
