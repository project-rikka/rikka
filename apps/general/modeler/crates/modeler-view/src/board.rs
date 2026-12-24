use glam::{Vec2, Vec3};
use rikka_gpu::Pixels;
use rikka_renderer::{Reclaimer, Renderer, TextureId};
use rikka_renderer_3d::{
    BuiltinTemplate, Draw, Frame, MaterialDesc, MaterialId, MaterialState, MaterialTemplate,
    MeshData, MeshId, OverlayBatch, OverlayData, OverlayDepth, OverlayLines, Three, Value,
};
use rikka_rk3d::{Digest, Document, ElementRef, TextureSlot};

use crate::checker;
use crate::layout::texture_image;
use crate::{Told, words};

const CORNERS: [Vec2; 4] = [Vec2::ZERO, Vec2::X, Vec2::ONE, Vec2::Y];
const BEHIND: f32 = -0.01;
const CELLS: u32 = 8;
const LINE: [u8; 4] = [128, 128, 136, 60];
const RIM: [u8; 4] = [170, 170, 180, 200];

/// What a UV map lies on, worked out on the CPU.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Backdrop {
    size: [u32; 2],
    rgba: Vec<u8>,
}

/// A changed piece of a picture, from its upper left.
#[derive(Clone, PartialEq, Eq)]
pub struct Piece {
    pub origin: [u32; 2],
    pub extent: [u32; 2],
    pub rgba: Vec<u8>,
}

impl std::fmt::Debug for Piece {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Piece")
            .field("origin", &self.origin)
            .field("extent", &self.extent)
            .finish_non_exhaustive()
    }
}

impl Piece {
    pub(crate) fn upload(&self, renderer: &mut Renderer, texture: TextureId) -> Told<()> {
        let [width, height] = self.extent;
        let pixels = Pixels::srgb(width, height, self.rgba.clone());
        let uploads = renderer.uploads();
        uploads
            .update_region(texture, self.origin, pixels)
            .map_err(words)
    }
}

impl Backdrop {
    /// A square picture of four bytes a pixel.
    #[must_use]
    pub fn square(size: u32, rgba: Vec<u8>) -> Backdrop {
        Backdrop {
            size: [size; 2],
            rgba,
        }
    }

    /// Numbered squares that show how a map stretches.
    #[must_use]
    pub fn checker() -> Backdrop {
        Backdrop {
            size: [checker::SIZE; 2],
            rgba: checker::squares(),
        }
    }

    /// Which image a material shows in a slot, to tell when it changed.
    #[must_use]
    pub fn digest(document: &Document, material: &ElementRef, slot: TextureSlot) -> Option<Digest> {
        let image = texture_image(document, material, slot).ok()??;
        Some(Digest::from_bytes(&image.bytes))
    }

    pub(crate) fn upload(&self, renderer: &mut Renderer) -> Told<TextureId> {
        let [width, height] = self.size;
        let pixels = Pixels::srgb(width, height, self.rgba.clone());
        let texture = renderer.uploads().create(pixels).map_err(words)?;
        renderer.reclaim();
        Ok(texture)
    }

    /// The image a material shows in a slot.
    pub fn image(
        document: &Document,
        material: &ElementRef,
        slot: TextureSlot,
    ) -> Told<Option<Backdrop>> {
        let Some(image) = texture_image(document, material, slot)? else {
            return Ok(None);
        };
        let image = rikka_image::Image::from_bytes(&image.bytes).map_err(words)?;
        let (width, height) = image.dimensions();
        Ok(Some(Backdrop {
            size: [width, height],
            rgba: image.rgba8().to_vec(),
        }))
    }
}

/// The unit square of a UV map on the GPU: a picture, or a grid when there is none.
#[derive(Debug)]
pub struct Board {
    shown: Option<Shown>,
    lines: Vec<Vec3>,
    colors: Vec<[u8; 4]>,
    reclaimer: Reclaimer,
}

#[derive(Debug)]
struct Shown {
    mesh: MeshId,
    material: MaterialId,
    texture: TextureId,
}

impl Board {
    #[must_use]
    pub fn new(renderer: &mut Renderer) -> Board {
        let share = |step: u32| step as f32 / CELLS as f32;
        let rules = (1..CELLS).flat_map(|step| {
            let at = share(step);
            [
                [Vec3::new(at, 0.0, 0.0), Vec3::new(at, 1.0, 0.0)],
                [Vec3::new(0.0, at, 0.0), Vec3::new(1.0, at, 0.0)],
            ]
        });
        let rim = (0..4).map(|at| [at, (at + 1) % 4].map(|at: usize| CORNERS[at].extend(0.0)));
        let mut lines: Vec<Vec3> = rules.flatten().collect();
        let mut colors = vec![LINE; lines.len()];
        lines.extend(rim.flatten());
        colors.resize(lines.len(), RIM);
        Board {
            shown: None,
            lines,
            colors,
            reclaimer: renderer.uploads().reclaimer(),
        }
    }

    /// Hangs a picture up in the place of the one before.
    pub fn hang(&mut self, renderer: &mut Renderer, backdrop: Option<&Backdrop>) -> Told<()> {
        if let Some(before) = self.shown.take() {
            let mut three = renderer.three();
            three.destroy_mesh(before.mesh).map_err(words)?;
            three.destroy_material(before.material).map_err(words)?;
            self.reclaimer.texture(before.texture);
        }
        let Some(backdrop) = backdrop else {
            return Ok(());
        };
        let texture = backdrop.upload(renderer)?;
        let positions = [0, 1, 2, 0, 2, 3].map(|at| CORNERS[at].extend(BEHIND));
        let data = MeshData {
            positions: &positions,
            normals: &[Vec3::Z; 6],
            uvs: &positions.map(|at| Vec2::new(at.x, 1.0 - at.y)),
            ..MeshData::default()
        };
        let state = MaterialState::opaque().double_sided().shadows(false, false);
        let desc = MaterialDesc::new(&MaterialTemplate::builtin(BuiltinTemplate::Unlit))
            .state(state)
            .with("color_texture", Value::from(texture))
            .map_err(words)?;
        let mut three = renderer.three();
        self.shown = Some(Shown {
            mesh: three.create_mesh(&data).map_err(words)?,
            material: three.create_material(desc).map_err(words)?,
            texture,
        });
        Ok(())
    }

    /// Changes a piece of the picture.
    pub fn redraw(&self, renderer: &mut Renderer, piece: &Piece) -> Told<()> {
        match &self.shown {
            Some(shown) => piece.upload(renderer, shown.texture),
            None => Ok(()),
        }
    }

    /// Adds the board to a frame.
    pub fn draw(&self, frame: &mut Frame) {
        if let Some(shown) = &self.shown {
            frame.draw(Draw::new(shown.mesh, shown.material));
        }
        let source = frame.overlay_data(&OverlayData {
            positions: &self.lines,
            colors: &self.colors,
            indices: &[],
        });
        let first = match self.shown {
            Some(_) => self.lines.len() - 2 * CORNERS.len(),
            None => 0,
        };
        let count = (self.lines.len() - first) as u32;
        let lines = OverlayBatch::new(source, OverlayLines::new(1.0));
        let lines = lines.depth(OverlayDepth::Always).range(first as u32, count);
        frame.overlay(lines);
    }
}

impl Drop for Board {
    fn drop(&mut self) {
        if let Some(shown) = self.shown.take() {
            self.reclaimer.texture(shown.texture);
        }
    }
}
