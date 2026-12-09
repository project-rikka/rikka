use std::f32::consts::TAU;

use animator_cast::Shot;
use animator_motion::CameraMotion;
use rikka_model::glam::{Mat4, Vec3};
use rikka_model::mmd::{VmdCameraFrame, VmdCameraInterpolation};
use rikka_model::{
    Animation, Camera, CameraId, Model, Node, NodeId, Projection, Transform, Warning,
};

use crate::channels::{time_of, transform_channels};
use crate::company::{Company, last_anchored_frame};
use crate::error::{Error, Result};
use crate::figure::Baked;
use crate::source::FigureSource;

const NAME: &str = "Camera";
const FOV_STEADY: f32 = 1e-4;

#[derive(Clone, Copy, Debug)]
pub(crate) struct Filmed {
    pub(crate) shot: Shot,
    pub(crate) mount: Option<Mat4>,
}

impl Filmed {
    pub(crate) fn placement(&self) -> Mat4 {
        self.shot.placement(self.mount)
    }

    fn world_shot(&self) -> Shot {
        self.mount
            .map_or(self.shot, |mount| self.shot.unmounted(mount))
    }
}

pub(crate) fn followed(motion: &CameraMotion) -> Vec<String> {
    motion
        .follows()
        .all_keys()
        .filter_map(|follow| follow.anchor.as_ref())
        .map(|anchor| anchor.figure.clone())
        .collect()
}

pub(crate) fn frames(motion: &CameraMotion, figures: &[FigureSource]) -> usize {
    let followed = followed(motion);
    motion
        .last_frame()
        .max(last_anchored_frame(figures, &followed)) as usize
        + 1
}

pub(crate) fn filmed(motion: &CameraMotion, company: &Company<'_>, frames: usize) -> Vec<Filmed> {
    (0..frames)
        .map(|frame| {
            let time = time_of(frame as u32);
            let shot = motion.pose_at(time).map_or_else(Shot::default, Shot::from);
            let mount = motion
                .follow_at(time)
                .and_then(|anchor| company.frame_of(&anchor.figure, &anchor.bone, frame));
            Filmed { shot, mount }
        })
        .collect()
}

pub(crate) fn animated(
    motion: &CameraMotion,
    company: &Company<'_>,
    frames: usize,
) -> Result<Baked> {
    if motion.is_empty() {
        return Err(Error::NoMotion);
    }
    let filmed = filmed(motion, company, frames);
    let first = filmed.first().ok_or(Error::NoMotion)?.shot;
    let mut warnings = Vec::new();
    if filmed
        .iter()
        .any(|filmed| (filmed.shot.fov() - first.fov()).abs() > FOV_STEADY)
    {
        warnings.push(Warning::Unsupported(
            "the field of view is written at its first key: its changes are not animated"
                .to_owned(),
        ));
    }
    if filmed.iter().any(|filmed| !filmed.shot.is_perspective()) {
        warnings.push(Warning::Unsupported(
            "orthographic camera keys are written as perspective".to_owned(),
        ));
    }
    let samples: Vec<Transform> = filmed
        .iter()
        .map(|filmed| {
            let (_, rotation, translation) = filmed.placement().to_scale_rotation_translation();
            Transform {
                translation,
                rotation,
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
        *y_fov = first.fov();
    }
    model.cameras.push(Camera::new(NAME).projection(projection));
    let mut animation = Animation::new(NAME);
    animation.channels = transform_channels(NodeId(0), &samples, Transform::IDENTITY);
    model.animations.push(animation);
    Ok(Baked { model, warnings })
}

pub(crate) fn vmd_keys(
    motion: &CameraMotion,
    company: &Company<'_>,
    frames: usize,
) -> (Vec<VmdCameraFrame>, Vec<Warning>) {
    if !motion.follows_anyone() {
        return (motion.keys().to_vec(), Vec::new());
    }
    let mut held: Option<Vec3> = None;
    let keys = filmed(motion, company, frames)
        .iter()
        .enumerate()
        .map(|(frame, filmed)| {
            let shot = filmed.world_shot();
            let angles = match held {
                Some(before) => unwrapped(before, shot.angles()),
                None => shot.angles(),
            };
            held = Some(angles);
            shot.with_angles(angles)
                .keyed(frame as u32, VmdCameraInterpolation::default())
        })
        .collect();
    let warnings = vec![Warning::Unsupported(
        "VMD cannot follow a bone, so the camera is written as a key on every frame".to_owned(),
    )];
    (keys, warnings)
}

fn unwrapped(before: Vec3, angles: Vec3) -> Vec3 {
    let near = |before: f32, angle: f32| angle + ((before - angle) / TAU).round() * TAU;
    Vec3::new(
        near(before.x, angles.x),
        near(before.y, angles.y),
        near(before.z, angles.z),
    )
}
