use glam::Vec3;
use rikka_gpu::Pixels;
use rikka_model::Instance;
use rikka_model_gpu::GpuModel;
use rikka_renderer::{Reclaimer, Renderer, TextureId};
use rikka_renderer_3d::{
    BuiltinTemplate, Camera, Cull, Draw, Frame, Light, MaterialDesc, MaterialId, MaterialState,
    MaterialTemplate, MeshData, MeshId, Outline, OverlayBatch, OverlayData, OverlayLines,
    ShadowQuality, Three, ToneMapping, Value,
};

use crate::checker;
use crate::staged::{Flat, Form, Staged};
use crate::subject::Mode;
use crate::{Told, words};

const TOON_AMBIENT: f32 = 0.1;
const TOON_KEY: f32 = 0.9;
const AMBIENT: f32 = 0.25;
const KEY: f32 = 3.0;
const FILL: f32 = 0.8;
const OUTSIDE: Vec3 = Vec3::new(0.12, 0.3, 0.75);
const INSIDE: Vec3 = Vec3::new(0.85, 0.05, 0.05);
const ROUGHNESS: f32 = 0.95;
const LINE_WIDTH: f32 = 1.2;
const LIFT: f32 = 0.0015;
const LINE: [u8; 4] = [20, 24, 32, 255];

enum Kind {
    Model {
        gpu: Box<GpuModel>,
        instance: Box<Instance>,
        is_toon: bool,
    },
    Flat {
        mesh: Option<MeshId>,
        materials: Vec<MaterialId>,
        textures: Vec<TextureId>,
        lines: Vec<Vec3>,
        reclaimer: Reclaimer,
    },
}

/// A subject on the GPU.
pub struct Stage {
    kind: Kind,
}

impl std::fmt::Debug for Stage {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Stage").finish_non_exhaustive()
    }
}

fn material(
    renderer: &mut Renderer,
    builtin: BuiltinTemplate,
    state: MaterialState,
    values: Vec<(&str, Value)>,
) -> Told<MaterialId> {
    let mut desc =
        MaterialDesc::new(&MaterialTemplate::builtin(builtin)).state(state.shadows(false, false));
    for (name, value) in values {
        desc = desc.with(name, value).map_err(words)?;
    }
    renderer.three().create_material(desc).map_err(words)
}

fn flat(renderer: &mut Renderer, flat: Flat, mode: &Mode) -> Told<Kind> {
    let reclaimer = renderer.uploads().reclaimer();
    let mesh = match flat.positions.is_empty() {
        true => None,
        false => Some(
            renderer
                .three()
                .create_mesh(&MeshData {
                    positions: &flat.positions,
                    normals: &flat.normals,
                    uvs: &flat.uvs,
                    colors: &flat.colors,
                    ..MeshData::default()
                })
                .map_err(words)?,
        ),
    };
    let mut textures = Vec::new();
    let painted = || ("vertex_color", Value::Enum("srgb".to_owned()));
    let matte = || ("roughness", Value::from(ROUGHNESS));
    let both_sides = MaterialState::opaque().double_sided();
    let materials = match mode {
        Mode::Facing => {
            let outside = MaterialState::opaque().cull(Cull::Back);
            let inside = MaterialState::opaque().cull(Cull::Front);
            vec![
                material(
                    renderer,
                    BuiltinTemplate::Workbench,
                    outside,
                    vec![("base_color", Value::from(OUTSIDE)), matte()],
                )?,
                material(
                    renderer,
                    BuiltinTemplate::Unlit,
                    inside,
                    vec![("base_color", Value::from(INSIDE.extend(1.0)))],
                )?,
            ]
        }
        Mode::Checker => {
            let pixels = Pixels::srgb(checker::SIZE, checker::SIZE, checker::squares());
            let texture = renderer.uploads().create(pixels).map_err(words)?;
            renderer.reclaim();
            textures.push(texture);
            let values = vec![
                ("color_source", Value::Enum("texture".to_owned())),
                ("base_color_texture", Value::from(texture)),
                painted(),
                matte(),
            ];
            vec![material(
                renderer,
                BuiltinTemplate::Workbench,
                both_sides,
                values,
            )?]
        }
        _ => vec![material(
            renderer,
            BuiltinTemplate::Workbench,
            both_sides,
            vec![painted(), matte()],
        )?],
    };
    Ok(Kind::Flat {
        mesh,
        materials,
        textures,
        lines: flat.lines,
        reclaimer,
    })
}

impl Stage {
    pub fn upload(renderer: &mut Renderer, staged: Staged) -> Told<Stage> {
        let kind = match staged.form {
            Form::Model { prepared, is_toon } => {
                let gpu = GpuModel::upload_prepared(renderer, prepared).map_err(words)?;
                let instance = gpu.instance();
                Kind::Model {
                    gpu: Box::new(gpu),
                    instance: Box::new(instance),
                    is_toon,
                }
            }
            Form::Flat { flat: form, mode } => flat(renderer, form, &mode)?,
        };
        Ok(Stage { kind })
    }

    /// Draws the subject, with its lights, into a new frame.
    pub fn frame(&self, camera: Camera) -> Frame {
        let mut frame = Frame::new(camera);
        frame.tone_mapping(ToneMapping::Clamp).outline(Outline {
            enabled: false,
            ..Outline::default()
        });
        match &self.kind {
            Kind::Model {
                gpu,
                instance,
                is_toon,
            } => {
                light(&mut frame, *is_toon);
                gpu.draw(&mut frame, instance);
            }
            Kind::Flat {
                mesh,
                materials,
                lines,
                ..
            } => {
                frame.ambient(Vec3::ONE);
                for (mesh, material) in mesh
                    .iter()
                    .flat_map(|mesh| materials.iter().map(move |material| (*mesh, *material)))
                {
                    frame.draw(Draw::new(mesh, material));
                }
                if !lines.is_empty() {
                    let colors = vec![LINE; lines.len()];
                    let source = frame.overlay_data(&OverlayData {
                        positions: lines,
                        colors: &colors,
                        indices: &[],
                    });
                    let distance = camera.position().distance(lines[0]).max(LIFT);
                    let batch = OverlayBatch::new(source, OverlayLines::new(LINE_WIDTH));
                    frame.overlay(batch.bias(LIFT / distance));
                }
            }
        }
        frame
    }
}

fn light(frame: &mut Frame, is_toon: bool) {
    if is_toon {
        frame.ambient(Vec3::splat(TOON_AMBIENT)).light(
            Light::directional(Vec3::new(-0.35, -0.6, -0.7))
                .intensity(TOON_KEY)
                .shadow(ShadowQuality::None),
        );
        return;
    }
    frame
        .ambient(Vec3::splat(AMBIENT))
        .light(
            Light::directional(Vec3::new(-0.4, -0.9, -0.5))
                .intensity(KEY)
                .shadow(ShadowQuality::Medium),
        )
        .light(
            Light::directional(Vec3::new(0.6, -0.2, 0.5))
                .intensity(FILL)
                .shadow(ShadowQuality::None),
        );
}

impl Stage {
    /// Gives the meshes and materials back. Textures follow on their own.
    pub fn strike(self, renderer: &mut Renderer) {
        if let Kind::Flat {
            mesh, materials, ..
        } = &self.kind
        {
            let mut three = renderer.three();
            if let Some(mesh) = mesh {
                let _ = three.destroy_mesh(*mesh);
            }
            for material in materials {
                let _ = three.destroy_material(*material);
            }
        }
    }
}

impl Drop for Stage {
    fn drop(&mut self) {
        if let Kind::Flat {
            textures,
            reclaimer,
            ..
        } = &mut self.kind
        {
            for texture in textures.drain(..) {
                reclaimer.texture(texture);
            }
        }
    }
}
