use glam::{Vec2, Vec3};
use rikka_mesh_edit::{EditMesh, FaceId, Flags, SelectMode};
use rikka_renderer::{Reclaimer, Renderer, TextureId};
use rikka_renderer_3d::{
    BuiltinTemplate, Draw, Frame, MaterialDesc, MaterialId, MaterialState, MaterialTemplate,
    MeshData, MeshId, MeshUpdate, OverlayBatch, OverlayData, OverlayDepth, OverlayLines,
    OverlayPoints, OverlayTriangles, StudioLight, StudioLighting, Three, Value,
};
use rikka_rk3d::{Document, ElementRef, Key};

use crate::board::{Backdrop, Piece};
use crate::{Told, words};

const SURFACE: [u8; 4] = [246, 246, 250, 255];
const PICKED_SURFACE: [u8; 4] = [255, 176, 96, 255];
const EDGE: [u8; 4] = [24, 28, 36, 120];
const POINT: [u8; 4] = [24, 28, 36, 220];
const PICKED: [u8; 4] = [255, 122, 0, 255];
const SEAM: [u8; 4] = [220, 40, 60, 255];
const SHARP: [u8; 4] = [30, 170, 230, 255];
const MAP_EDGE: [u8; 4] = [24, 28, 36, 70];
const PINNED: [u8; 4] = [230, 30, 40, 255];
const ISLE: [u8; 4] = [150, 160, 190, 70];
const PICKED_ISLE: [u8; 4] = [255, 140, 40, 110];
const TURNED_OVER: [u8; 4] = [255, 0, 200, 170];
const EVEN: [f32; 3] = [40.0, 90.0, 255.0];
const STRETCHED: [f32; 3] = [255.0, 50.0, 30.0];
const STRETCH_ALPHA: u8 = 150;
/// The stretch at which the color is fully that of stretched faces.
const MOST_STRETCH: f32 = 2.0;
const EDGE_WIDTH: f32 = 1.0;
const POINT_SIZE: f32 = 3.0;
const BEHIND: f32 = 0.25;
const ROUGHNESS: f32 = 0.95;
const AMBIENT: Vec3 = Vec3::splat(0.12);
/// The key light, a fill from the other side and one from below, as the viewer sees them.
const LIGHTS: [(Vec3, f32, f32); 3] = [
    (Vec3::new(-0.35, 0.5, 0.8), 1.25, 0.35),
    (Vec3::new(0.8, 0.1, 0.5), 0.25, 0.5),
    (Vec3::new(0.2, -0.9, 0.2), 0.12, 0.6),
];

fn lighting() -> StudioLighting {
    let mut lighting = StudioLighting {
        ambient: AMBIENT,
        ..StudioLighting::default()
    };
    for (light, (direction, strength, wrap)) in lighting.lights.iter_mut().zip(LIGHTS) {
        *light = StudioLight {
            direction,
            diffuse: Vec3::splat(strength),
            specular: Vec3::ZERO,
            wrap,
        };
    }
    lighting
}

/// The mesh someone edits, with its edges and what is picked, worked out on the CPU.
#[derive(Clone, Debug, Default)]
pub struct Workpiece {
    positions: Vec<Vec3>,
    normals: Vec<Vec3>,
    colors: Vec<[u8; 4]>,
    uvs: Vec<Vec2>,
    lines: Vec<Vec3>,
    line_colors: Vec<[u8; 4]>,
    points: Vec<Vec3>,
    point_colors: Vec<[u8; 4]>,
    depth: OverlayDepth,
    /// The surface is a see-through sheet instead of a lit body.
    is_flat: bool,
    /// Faces beside those that show a picture, as corners with normals.
    beside: Vec<(Vec3, Vec3)>,
}

/// How a picture on a workpiece is lit.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum Shade {
    #[default]
    Lit,
    /// Every color as it is in the picture.
    Plain,
}

fn stretched(stretch: f32) -> [u8; 4] {
    if !stretch.is_finite() {
        return TURNED_OVER;
    }
    let share = ((stretch - 1.0) / (MOST_STRETCH - 1.0)).clamp(0.0, 1.0);
    let [r, g, b] = [0, 1, 2].map(|at| {
        let mixed = EVEN[at] + (STRETCHED[at] - EVEN[at]) * share;
        mixed.round() as u8
    });
    [r, g, b, STRETCH_ALPHA]
}

impl Workpiece {
    /// A UV map laid out as a flat mesh. `stretches` colors its faces by how far they are
    /// stretched.
    #[must_use]
    pub fn flat(mesh: &EditMesh, pinned: &[bool], stretches: Option<&[f32]>) -> Workpiece {
        let mut piece = Workpiece::of(mesh, None, |face| {
            let stretch = stretches.and_then(|stretches| stretches.get(face.index()));
            match (mesh.is_face_selected(face), stretch) {
                (true, _) => PICKED_ISLE,
                (false, Some(stretch)) => stretched(*stretch),
                (false, None) => ISLE,
            }
        });
        (piece.depth, piece.is_flat) = (OverlayDepth::Always, true);
        for vert in mesh.verts().filter(|&vert| !mesh.is_vert_hidden(vert)) {
            if pinned.get(vert.index()) == Some(&true) {
                piece.points.push(mesh.position(vert));
                piece.point_colors.push(PINNED);
            }
        }
        piece
    }

    /// The parts a material is on, for painting it: its faces show the picture on the bench, the
    /// others are bare.
    #[must_use]
    pub fn painted(document: &Document, material: &ElementRef, uv: Option<&Key>) -> Workpiece {
        let mut piece = Workpiece::default();
        for (place, part) in document.parts_showing(material) {
            let mesh = &part.mesh;
            let shows = part.faces_showing(&place, material);
            let map = mesh.uv_map_or_first(uv);
            let normals = mesh.to_polymesh().corner_normals();
            let triangles = mesh.triangles();
            for (corners, &face) in triangles.corners.iter().zip(&triangles.faces) {
                for corner in corners.map(|corner| corner as usize) {
                    let at = mesh.positions[mesh.corners[corner] as usize];
                    match map.filter(|_| shows[face as usize]) {
                        Some(map) => {
                            let uv = map.values[corner];
                            piece.positions.push(at);
                            piece.normals.push(normals[corner]);
                            piece.colors.push([255; 4]);
                            piece.uvs.push(Vec2::new(uv.x, 1.0 - uv.y));
                        }
                        None => piece.beside.push((at, normals[corner])),
                    }
                }
            }
        }
        piece
    }

    /// The edges of the UV map of a material.
    #[must_use]
    pub fn map(document: &Document, material: &ElementRef, uv: Option<&Key>) -> Workpiece {
        let mut piece = Workpiece {
            depth: OverlayDepth::Always,
            is_flat: true,
            ..Workpiece::default()
        };
        for (place, part) in document.parts_showing(material) {
            let mesh = &part.mesh;
            let shows = part.faces_showing(&place, material);
            let Some(map) = mesh.uv_map_or_first(uv) else {
                continue;
            };
            for face in (0..mesh.face_count()).filter(|&face| shows[face]) {
                let corners = mesh.face_corners(face);
                let last = corners.end - 1;
                for corner in corners.clone() {
                    let next = match corner == last {
                        true => corners.start,
                        false => corner + 1,
                    };
                    for corner in [corner, next] {
                        piece.lines.push(map.values[corner].extend(0.0));
                        piece.line_colors.push(MAP_EDGE);
                    }
                }
            }
        }
        piece
    }

    /// With `through`, edges and points behind the surface shimmer through. A UV map lets it show
    /// what the bench is dressed in.
    #[must_use]
    pub fn new(mesh: &EditMesh, through: bool, uv: Option<&str>) -> Workpiece {
        let mut piece = Workpiece::of(mesh, uv, |face| match mesh.is_face_selected(face) {
            true => PICKED_SURFACE,
            false => SURFACE,
        });
        if !through {
            return piece;
        }
        piece.depth = OverlayDepth::Faded(BEHIND);
        if mesh.select_mode() == SelectMode::FACE {
            for face in mesh.faces().filter(|&face| !mesh.is_face_hidden(face)) {
                let corners = mesh.face_verts_vec(face);
                let middle: Vec3 = corners.iter().map(|&vert| mesh.position(vert)).sum();
                piece.points.push(middle / corners.len() as f32);
                piece.point_colors.push(match mesh.is_face_selected(face) {
                    true => PICKED,
                    false => POINT,
                });
            }
        }
        piece
    }

    fn of(mesh: &EditMesh, uv: Option<&str>, color: impl Fn(FaceId) -> [u8; 4]) -> Workpiece {
        let mut piece = Workpiece {
            depth: OverlayDepth::Tested,
            ..Workpiece::default()
        };
        let uvs = uv.and_then(|uv| mesh.loop_uvs(uv));
        let mode = mesh.select_mode();
        let triangles = mesh.tessellate();
        for face in mesh.faces().filter(|&face| !mesh.is_face_hidden(face)) {
            let is_smooth = mesh.face_flags(face).contains(Flags::SMOOTH);
            let color = color(face);
            for corner in triangles.face_triangles(face).iter().flatten() {
                let vert = mesh.loop_vert(*corner);
                piece.positions.push(mesh.position(vert));
                piece.normals.push(match is_smooth {
                    true => mesh.vert_normal(vert),
                    false => mesh.face_normal(face),
                });
                piece.colors.push(color);
                if let Some(uvs) = uvs {
                    let uv = uvs[corner.index()];
                    piece.uvs.push(Vec2::new(uv.x, 1.0 - uv.y));
                }
            }
        }
        for edge in mesh.edges().filter(|&edge| !mesh.is_edge_hidden(edge)) {
            let flags = mesh.edge_flags(edge);
            let own = if flags.contains(Flags::SEAM) {
                SEAM
            } else if flags.contains(Flags::SHARP) {
                SHARP
            } else {
                EDGE
            };
            for vert in mesh.edge_verts(edge) {
                let is_picked = mesh.is_edge_selected(edge)
                    || (mode.contains(SelectMode::VERT) && mesh.is_vert_selected(vert));
                piece.lines.push(mesh.position(vert));
                piece.line_colors.push(if is_picked { PICKED } else { own });
            }
        }
        if mode.contains(SelectMode::VERT) {
            for vert in mesh.verts().filter(|&vert| !mesh.is_vert_hidden(vert)) {
                piece.points.push(mesh.position(vert));
                piece.point_colors.push(match mesh.is_vert_selected(vert) {
                    true => PICKED,
                    false => POINT,
                });
            }
        }
        piece
    }
}

/// A workpiece on the GPU.
#[derive(Debug)]
pub struct Bench {
    surface: Option<(MeshId, Shape)>,
    bare: MaterialId,
    dress: Option<(MaterialId, TextureId)>,
    shade: Shade,
    beside: Option<MeshId>,
    piece: Workpiece,
    reclaimer: Reclaimer,
}

/// Meshes of one shape take each other's place without new memory.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Shape {
    corners: usize,
    has_uvs: bool,
}

fn surface(renderer: &mut Renderer, texture: Option<TextureId>, shade: Shade) -> Told<MaterialId> {
    let state = MaterialState::opaque().double_sided().shadows(false, false);
    let template = MaterialTemplate::builtin(BuiltinTemplate::Workbench);
    let mut desc = MaterialDesc::new(&template)
        .state(state)
        .with("vertex_color", Value::Enum("srgb".to_owned()))
        .and_then(|desc| desc.with("roughness", Value::from(ROUGHNESS)))
        .map_err(words)?;
    if shade == Shade::Plain {
        desc = desc
            .with("lighting", Value::Enum("flat".to_owned()))
            .map_err(words)?;
    }
    if let Some(texture) = texture {
        desc = desc
            .with("color_source", Value::Enum("texture".to_owned()))
            .and_then(|desc| desc.with("base_color_texture", Value::from(texture)))
            .map_err(words)?;
    }
    renderer.three().create_material(desc).map_err(words)
}

impl Bench {
    pub fn new(renderer: &mut Renderer) -> Told<Bench> {
        Ok(Bench {
            surface: None,
            bare: surface(renderer, None, Shade::Lit)?,
            dress: None,
            shade: Shade::default(),
            beside: None,
            piece: Workpiece::default(),
            reclaimer: renderer.uploads().reclaimer(),
        })
    }

    /// Shows a picture on workpieces with a UV map, or their bare surface.
    pub fn dress(&mut self, renderer: &mut Renderer, backdrop: Option<&Backdrop>) -> Told<()> {
        if let Some((material, texture)) = self.dress.take() {
            renderer.three().destroy_material(material).map_err(words)?;
            self.reclaimer.texture(texture);
        }
        if let Some(backdrop) = backdrop {
            let texture = backdrop.upload(renderer)?;
            self.dress = Some((surface(renderer, Some(texture), self.shade)?, texture));
        }
        Ok(())
    }

    /// Lights the picture another way.
    pub fn shade(&mut self, renderer: &mut Renderer, shade: Shade) -> Told<()> {
        if std::mem::replace(&mut self.shade, shade) == shade {
            return Ok(());
        }
        if let Some((material, texture)) = &mut self.dress {
            let before = std::mem::replace(material, surface(renderer, Some(*texture), shade)?);
            renderer.three().destroy_material(before).map_err(words)?;
        }
        Ok(())
    }

    /// Changes a piece of the picture.
    pub fn redraw(&self, renderer: &mut Renderer, piece: &Piece) -> Told<()> {
        match self.dress {
            Some((_, texture)) => piece.upload(renderer, texture),
            None => Ok(()),
        }
    }

    /// Shows a changed workpiece. One with as many corners as before is only moved.
    pub fn lay(&mut self, renderer: &mut Renderer, piece: Workpiece) -> Told<()> {
        let shape = Shape {
            corners: match piece.is_flat {
                true => 0,
                false => piece.positions.len(),
            },
            has_uvs: !piece.uvs.is_empty(),
        };
        let mut three = renderer.three();
        match self.surface {
            Some((mesh, known)) if known == shape => {
                let update = MeshUpdate {
                    positions: &piece.positions,
                    normals: &piece.normals,
                    colors: &piece.colors,
                    uvs: &piece.uvs,
                    ..MeshUpdate::default()
                };
                three.update_mesh(mesh, &update).map_err(words)?;
            }
            before => {
                self.surface = None;
                if let Some((mesh, _)) = before {
                    three.destroy_mesh(mesh).map_err(words)?;
                }
                if shape.corners > 0 {
                    let data = MeshData {
                        positions: &piece.positions,
                        normals: &piece.normals,
                        colors: &piece.colors,
                        uvs: &piece.uvs,
                        ..MeshData::default()
                    };
                    self.surface = Some((three.create_mesh(&data).map_err(words)?, shape));
                }
            }
        }
        if let Some(before) = self.beside.take() {
            three.destroy_mesh(before).map_err(words)?;
        }
        if !piece.beside.is_empty() {
            let (positions, normals): (Vec<Vec3>, Vec<Vec3>) = piece.beside.iter().copied().unzip();
            let data = MeshData {
                positions: &positions,
                normals: &normals,
                colors: &vec![SURFACE; positions.len()],
                ..MeshData::default()
            };
            self.beside = Some(three.create_mesh(&data).map_err(words)?);
        }
        self.piece = piece;
        Ok(())
    }

    /// Adds the workpiece to a frame.
    pub fn draw(&self, frame: &mut Frame) {
        if let Some((mesh, _)) = self.surface {
            frame.studio_lighting(lighting());
            let dress = self.dress.filter(|_| !self.piece.uvs.is_empty());
            let material = dress.map_or(self.bare, |(material, _)| material);
            frame.draw(Draw::new(mesh, material));
        }
        if let Some(mesh) = self.beside {
            frame.studio_lighting(lighting());
            frame.draw(Draw::new(mesh, self.bare));
        }
        let piece = &self.piece;
        let depth = piece.depth;
        if piece.is_flat && !piece.positions.is_empty() {
            let source = frame.overlay_data(&OverlayData {
                positions: &piece.positions,
                colors: &piece.colors,
                indices: &[],
            });
            frame.overlay(OverlayBatch::new(source, OverlayTriangles::new()).depth(depth));
        }
        if !piece.lines.is_empty() {
            let source = frame.overlay_data(&OverlayData {
                positions: &piece.lines,
                colors: &piece.line_colors,
                indices: &[],
            });
            let lines = OverlayLines::new(EDGE_WIDTH);
            frame.overlay(OverlayBatch::new(source, lines).depth(depth));
        }
        if !piece.points.is_empty() {
            let source = frame.overlay_data(&OverlayData {
                positions: &piece.points,
                colors: &piece.point_colors,
                indices: &[],
            });
            let points = OverlayPoints::new(POINT_SIZE);
            frame.overlay(OverlayBatch::new(source, points).depth(depth));
        }
    }
}

impl Drop for Bench {
    fn drop(&mut self) {
        if let Some((_, texture)) = self.dress.take() {
            self.reclaimer.texture(texture);
        }
    }
}
