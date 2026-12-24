use std::sync::Arc;

use glam::{Vec2, Vec3};
use modeler_figure::{Surface, worn};
use rikka_model_core::{Bounds, Model, Shading};
use rikka_model_gpu::{Prepared, UploadOptions};
use rikka_rk3d::{Document, Scope};
use rikka_rk3d_convert::{Purpose, to_model};

use crate::PARALLEL;
use crate::checker::colored;
use crate::subject::{Mode, Subject};
use crate::{Told, words};

const CLAY: [u8; 4] = [236, 232, 228, 255];
const GOLDEN: f32 = 0.618_034;
const NOTHING: Bounds = Bounds {
    min: Vec3::splat(-0.5),
    max: Vec3::splat(0.5),
};

#[derive(Default)]
pub(crate) struct Flat {
    pub(crate) positions: Vec<Vec3>,
    pub(crate) normals: Vec<Vec3>,
    pub(crate) uvs: Vec<Vec2>,
    pub(crate) colors: Vec<[u8; 4]>,
    pub(crate) lines: Vec<Vec3>,
}

pub(crate) enum Form {
    Model { prepared: Prepared, is_toon: bool },
    Flat { flat: Flat, mode: Mode },
}

/// A subject worked out on the CPU, ready to go to the GPU.
pub struct Staged {
    pub(crate) form: Form,
    bounds: Bounds,
    surfaces: Arc<Vec<Surface>>,
}

impl std::fmt::Debug for Staged {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Staged")
            .field("bounds", &self.bounds)
            .finish_non_exhaustive()
    }
}

fn heat(share: f32) -> [u8; 4] {
    if share <= 0.0 {
        return [40, 44, 72, 255];
    }
    colored(0.66 * (1.0 - share.clamp(0.0, 1.0)), 0.9, 0.55)
}

fn painted(surface: &Surface, document: &Document, mode: &Mode, index: usize) -> Flat {
    let mut flat = Flat::default();
    let Some(part) = document.part(&surface.place) else {
        return flat;
    };
    let mesh = &part.mesh;
    let mut poly = mesh.to_polymesh();
    poly.positions.clone_from(&surface.positions);
    let normals = poly.corner_normals();
    let uvs = mesh.uv_maps.first().map(|map| &map.values);
    let home = Scope::Part(surface.place.clone());
    let shares: Vec<f32> = match mode {
        Mode::Weights(bone) => match &mesh.weights {
            Some(weights) => (0..mesh.point_count())
                .map(|point| {
                    weights
                        .row(point)
                        .filter(|(joint, _)| {
                            weights.joints[usize::from(*joint)].resolved(&home) == *bone
                        })
                        .map(|(_, weight)| weight)
                        .sum()
                })
                .collect(),
            None => {
                let attach = part.definition.attach.as_ref();
                let is_held = attach.is_some_and(|attach| attach.resolved(&home) == *bone);
                vec![f32::from(u8::from(is_held)); mesh.point_count()]
            }
        },
        _ => Vec::new(),
    };
    let own = colored((index as f32 * GOLDEN).fract(), 0.6, 0.6);
    for corners in &surface.corners {
        for &corner in corners {
            let corner = corner as usize;
            let point = mesh.corners[corner] as usize;
            flat.positions.push(surface.positions[point]);
            flat.normals.push(normals[corner]);
            let uv = uvs.map_or(Vec2::ZERO, |uvs| uvs[corner]);
            flat.uvs.push(Vec2::new(uv.x, 1.0 - uv.y));
            flat.colors.push(match mode {
                Mode::Parts => own,
                Mode::Weights(_) => heat(shares[point]),
                Mode::Checker if uvs.is_none() => [255, 0, 255, 255],
                Mode::Checker => [255; 4],
                Mode::Shaded | Mode::Clay | Mode::Wire | Mode::Facing => CLAY,
            });
        }
    }
    if *mode == Mode::Wire {
        let around = poly.edge_faces();
        for (index, edge) in poly.edges.iter().enumerate() {
            let mut faces = around.get(index).iter();
            if faces.any(|&face| !surface.hidden[face as usize]) {
                flat.lines
                    .extend(edge.map(|point| surface.positions[point as usize]));
            }
        }
    }
    flat
}

impl Staged {
    pub fn new(subject: &Subject) -> Told<Staged> {
        let (document, outfit) = subject.standing()?;
        let surfaces = worn(&document, outfit.as_ref()).map_err(words)?;
        let bounds = Bounds::from_points(surfaces.iter().flat_map(|surface| {
            let shown = surface.shown_points();
            let points = surface.positions.iter().zip(shown);
            points
                .filter(|(_, shown)| *shown)
                .map(|(position, _)| *position)
        }));
        let form = match &subject.mode {
            Mode::Shaded => {
                let model: Model =
                    to_model(&document, outfit.as_ref(), Purpose::View).map_err(words)?;
                let is_toon = model
                    .materials
                    .iter()
                    .any(|material| matches!(material.shading, Shading::Toon(_)));
                Form::Model {
                    prepared: Prepared::new(Arc::new(model), &UploadOptions::default()),
                    is_toon,
                }
            }
            mode => {
                let indices: Vec<usize> = (0..surfaces.len()).collect();
                let painted = PARALLEL.grain(1).map(&indices, |&index| {
                    painted(&surfaces[index], &document, mode, index)
                });
                let mut flat = Flat::default();
                for mut part in painted {
                    flat.positions.append(&mut part.positions);
                    flat.normals.append(&mut part.normals);
                    flat.uvs.append(&mut part.uvs);
                    flat.colors.append(&mut part.colors);
                    flat.lines.append(&mut part.lines);
                }
                Form::Flat {
                    flat,
                    mode: mode.clone(),
                }
            }
        };
        Ok(Staged {
            form,
            bounds: match bounds.is_empty() {
                true => NOTHING,
                false => bounds,
            },
            surfaces: Arc::new(surfaces),
        })
    }

    /// The box around everything shown.
    #[must_use]
    pub fn bounds(&self) -> Bounds {
        self.bounds
    }

    #[must_use]
    pub fn surfaces(&self) -> &Arc<Vec<Surface>> {
        &self.surfaces
    }

    /// The color each part has in a picture of [`Mode::Parts`].
    #[must_use]
    pub fn legend(&self) -> Vec<(String, [u8; 4])> {
        self.surfaces
            .iter()
            .enumerate()
            .map(|(index, surface)| {
                let color = colored((index as f32 * GOLDEN).fract(), 0.6, 0.6);
                (surface.place.to_string(), color)
            })
            .collect()
    }
}
