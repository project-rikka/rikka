use animator_body::{Expression, Faces, MorphAmounts};
use animator_motion::{CameraMotion, standard_figure};
use rikka_model::glam::Vec3;
use rikka_model::mmd::{
    CAMERA_MOTION, Pmx, Vmd, VmdBoneFrame, VmdInterpolation, VmdLightFrame, VmdMorphFrame,
    VmdPropertyFrame,
};
use rikka_model::{Model, Node, NodeId, Transform, Warning};

use crate::camera;
use crate::channels::{moves, reduced};
use crate::company::Company;
use crate::error::{Error, Result};
use crate::figure::Baked;
use crate::format::{MotionFormat, Reason};
use crate::performance::{Performance, ik_bones};
use crate::source::FigureSource;

const SILENT_WEIGHT: f32 = 1e-4;
const ROOT_BONE: &str = "全ての親";
const UNSCALED: f32 = 1e-4;

pub(crate) struct Puppet<'a> {
    pub(crate) model: &'a Model,
    pub(crate) pmx: &'a Pmx,
    pub(crate) faces: &'a Faces,
    pub(crate) performance: &'a Performance,
    pub(crate) visible: &'a [bool],
    pub(crate) placement: Option<&'a [Transform]>,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct LeadingLight {
    pub(crate) color: Vec3,
    pub(crate) direction: Vec3,
}

pub(crate) fn figure(figure: &FigureSource, performance: &Performance) -> Result<Baked> {
    let mut warnings = Vec::new();
    let motion = match figure.model.extensions.get::<Pmx>() {
        Some(pmx) => puppet(
            &Puppet {
                model: &figure.model,
                pmx,
                faces: &figure.faces,
                performance,
                visible: &performance.visible,
                placement: None,
            },
            &mut warnings,
        ),
        None => retargeted(figure, performance, &mut warnings)?,
    };
    Ok(Baked {
        model: holding(motion),
        warnings,
    })
}

pub(crate) fn prop(puppet_of: &Puppet<'_>) -> Baked {
    let mut warnings = Vec::new();
    let motion = puppet(puppet_of, &mut warnings);
    Baked {
        model: holding(motion),
        warnings,
    }
}

pub(crate) fn camera(motion: &CameraMotion, company: &Company<'_>, frames: usize) -> Result<Baked> {
    if motion.is_empty() {
        return Err(Error::NoMotion);
    }
    let (cameras, warnings) = camera::vmd_keys(motion, company, frames);
    let motion = Vmd {
        model: CAMERA_MOTION.to_owned(),
        cameras,
        ..Vmd::default()
    };
    Ok(Baked {
        model: holding(motion),
        warnings,
    })
}

pub(crate) fn light(frames: &[LeadingLight], warnings: Vec<Warning>) -> Result<Baked> {
    if frames.is_empty() {
        return Err(Error::NoMotion);
    }
    let rows: Vec<Vec<f32>> = frames
        .iter()
        .map(|light| {
            let direction = light.direction.normalize_or(Vec3::NEG_Y);
            vec![
                light.color.x,
                light.color.y,
                light.color.z,
                direction.x,
                direction.y,
                direction.z,
            ]
        })
        .collect();
    let lights = reduced(&rows)
        .into_iter()
        .map(|(frame, row)| VmdLightFrame {
            frame,
            color: Vec3::new(row[0], row[1], row[2]),
            direction: Vec3::new(row[3], row[4], row[5]),
        })
        .collect();
    let motion = Vmd {
        model: CAMERA_MOTION.to_owned(),
        lights,
        ..Vmd::default()
    };
    Ok(Baked {
        model: holding(motion),
        warnings,
    })
}

fn holding(mut motion: Vmd) -> Model {
    motion.sort();
    let mut model = Model::default();
    model.nodes.push(Node::new(motion.model.clone()));
    model.roots.push(NodeId(0));
    model.extensions.insert(motion);
    model
}

fn puppet(puppet: &Puppet<'_>, warnings: &mut Vec<Warning>) -> Vmd {
    let Puppet {
        model,
        pmx,
        faces,
        performance,
        visible,
        placement,
    } = *puppet;
    let mut motion = Vmd {
        model: pmx.name.clone(),
        ..Vmd::default()
    };
    let root = placement.and_then(|_| pmx.bones.iter().position(|bone| bone.name == ROOT_BONE));
    if placement.is_some() && root.is_none() {
        warnings.push(Warning::Unsupported(format!(
            "the model has no \"{ROOT_BONE}\" bone, so its placement in the scene is left out"
        )));
    }
    for (index, bone) in pmx.bones.iter().enumerate() {
        let rest = model.node(bone.node).transform;
        let samples: Vec<Transform> = performance
            .inputs
            .iter()
            .enumerate()
            .map(|(frame, locals)| {
                let local = locals[bone.node.index()];
                let placed = match (root == Some(index), placement) {
                    (true, Some(placement)) => Transform::from_matrix(
                        placement[frame.min(placement.len() - 1)].to_matrix() * local.to_matrix(),
                    ),
                    _ => local,
                };
                offset(rest, placed)
            })
            .collect();
        if root == Some(index)
            && samples
                .iter()
                .any(|sample| (sample.scale - Vec3::ONE).abs().max_element() > UNSCALED)
        {
            warnings.push(Warning::Unsupported(
                "VMD cannot scale bones, so the placement's scale is left out".to_owned(),
            ));
        }
        lay_bone(&mut motion, &bone.name, &samples);
    }
    for (index, morph) in faces.morphs().iter().enumerate() {
        lay_morph(&mut motion, morph.name(), &performance.amounts, |amounts| {
            amounts.amount(index)
        });
    }
    let names: Vec<&str> = ik_bones(model)
        .into_iter()
        .map(|bone| pmx.bones[bone].name.as_str())
        .collect();
    lay_switches(&mut motion, &names, &performance.reaching, visible);
    motion
}

fn retargeted(
    figure: &FigureSource,
    performance: &Performance,
    warnings: &mut Vec<Warning>,
) -> Result<Vmd> {
    let body = figure.body.as_ref().ok_or(Error::Unsupported {
        format: MotionFormat::Vmd.name(),
        reason: Reason::NeedsMmdModel,
    })?;
    let (standard, standard_body) = standard_figure();
    let mut motion = Vmd {
        model: figure.name.clone(),
        ..Vmd::default()
    };
    let locals: Vec<Vec<Transform>> = performance
        .humans
        .iter()
        .map(|human| standard_body.locals(human.as_ref().unwrap_or(body.rest_pose())))
        .collect();
    for (at, node) in standard_body.driven_nodes().iter().enumerate() {
        let rest = standard.node(*node).transform;
        let samples: Vec<Transform> = locals.iter().map(|frame| offset(rest, frame[at])).collect();
        lay_bone(&mut motion, &standard.node(*node).name, &samples);
    }
    for expression in Expression::ALL {
        if figure.faces.has(expression) {
            lay_morph(
                &mut motion,
                expression.mmd_name(),
                &performance.amounts,
                |amounts| figure.faces.strength_in(amounts, expression),
            );
        }
    }
    if let Some(pmx) = standard.extensions.get::<Pmx>() {
        let released: Vec<(String, bool)> = ik_bones(standard)
            .into_iter()
            .map(|bone| (pmx.bones[bone].name.clone(), false))
            .collect();
        motion.properties.push(VmdPropertyFrame {
            frame: 0,
            visible: true,
            ik: released,
        });
    }
    if !figure.take.bones.is_empty() {
        warnings.push(Warning::Unsupported(
            "VMD retargets only the humanoid body of a figure that is not PMX: other bones are left out"
                .to_owned(),
        ));
    }
    if !figure.take.morphs.is_empty() {
        warnings.push(Warning::Unsupported(
            "VMD keeps only the standard expressions of a figure that is not PMX: other morphs are left out"
                .to_owned(),
        ));
    }
    Ok(motion)
}

fn offset(rest: Transform, local: Transform) -> Transform {
    Transform {
        translation: local.translation - rest.translation,
        rotation: rest.rotation.inverse() * local.rotation,
        scale: local.scale,
    }
}

fn lay_bone(motion: &mut Vmd, name: &str, samples: &[Transform]) {
    if !moves(samples, Transform::IDENTITY) {
        return;
    }
    motion.bones.extend(
        reduced(samples)
            .into_iter()
            .map(|(frame, value)| VmdBoneFrame {
                bone: name.to_owned(),
                frame,
                translation: value.translation,
                rotation: value.rotation,
                interpolation: VmdInterpolation::default(),
                physics_off: false,
            }),
    );
}

fn lay_morph(
    motion: &mut Vmd,
    name: &str,
    amounts: &[MorphAmounts],
    weight: impl Fn(&MorphAmounts) -> f32,
) {
    let samples: Vec<Vec<f32>> = amounts
        .iter()
        .map(|amounts| vec![weight(amounts)])
        .collect();
    if samples.iter().all(|row| row[0].abs() <= SILENT_WEIGHT) {
        return;
    }
    motion.morphs.extend(
        reduced(&samples)
            .into_iter()
            .map(|(frame, row)| VmdMorphFrame {
                morph: name.to_owned(),
                frame,
                weight: row[0],
            }),
    );
}

fn lay_switches(motion: &mut Vmd, names: &[&str], reaching: &[Vec<bool>], visible: &[bool]) {
    let mut held: (bool, &[bool]) = (true, &[]);
    for (frame, (visible, reaching)) in visible.iter().zip(reaching).enumerate() {
        let defaults = *visible && reaching.iter().all(|on| *on);
        let changed = match frame {
            0 => !defaults,
            _ => held != (*visible, reaching.as_slice()),
        };
        held = (*visible, reaching.as_slice());
        if changed {
            motion.properties.push(VmdPropertyFrame {
                frame: frame as u32,
                visible: *visible,
                ik: names
                    .iter()
                    .zip(reaching)
                    .map(|(name, on)| ((*name).to_owned(), *on))
                    .collect(),
            });
        }
    }
}
