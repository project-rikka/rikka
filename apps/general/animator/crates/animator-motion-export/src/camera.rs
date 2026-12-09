use animator_motion::CameraMotion;
use rikka_model::glam::{Mat3, Quat, Vec3};
use rikka_model::{
    Animation, Camera, CameraId, Model, Node, NodeId, Projection, Transform, Warning,
};

use crate::channels::{time_of, transform_channels};
use crate::error::{Error, Result};
use crate::figure::Baked;

const NAME: &str = "Camera";
const FOV_STEADY: f32 = 1e-4;

pub(crate) fn animated(motion: &CameraMotion) -> Result<Baked> {
    let poses: Vec<_> = (0..=motion.last_frame())
        .map(|frame| motion.pose_at(time_of(frame)))
        .collect::<Option<_>>()
        .ok_or(Error::NoMotion)?;
    let first = poses.first().ok_or(Error::NoMotion)?;
    let mut warnings = Vec::new();
    if poses
        .iter()
        .any(|pose| (pose.fov - first.fov).abs() > FOV_STEADY)
    {
        warnings.push(Warning::Unsupported(
            "the field of view is written at its first key: its changes are not animated"
                .to_owned(),
        ));
    }
    if poses.iter().any(|pose| !pose.perspective) {
        warnings.push(Warning::Unsupported(
            "orthographic camera keys are written as perspective".to_owned(),
        ));
    }
    let samples: Vec<Transform> = poses
        .iter()
        .map(|pose| {
            let eye = pose.eye();
            let forward = (pose.target - eye).normalize_or(pose.rotation() * Vec3::Z);
            let right = forward
                .cross(pose.rotation() * Vec3::Y)
                .normalize_or(Vec3::X);
            let up = right.cross(forward);
            Transform {
                translation: eye,
                rotation: Quat::from_mat3(&Mat3::from_cols(right, up, -forward)),
                scale: Vec3::ONE,
            }
        })
        .collect();

    let mut model = Model::default();
    let mut node = Node::new(NAME);
    node.camera = Some(CameraId(0));
    node.transform = samples[0];
    model.nodes.push(node);
    model.roots.push(NodeId(0));
    let mut projection = Projection::default();
    if let Projection::Perspective { y_fov, .. } = &mut projection {
        *y_fov = first.fov;
    }
    model.cameras.push(Camera::new(NAME).projection(projection));
    let mut animation = Animation::new(NAME);
    animation.channels = transform_channels(NodeId(0), &samples, Transform::IDENTITY);
    model.animations.push(animation);
    Ok(Baked { model, warnings })
}
