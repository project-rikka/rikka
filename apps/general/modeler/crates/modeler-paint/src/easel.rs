use glam::Vec3;
use rikka_gpu::Compute;
use rikka_rk3d::{Document, ElementRef, Key, TextureSlot};
use rikka_surface_paint::{Area, Canvas, Drawing, Spot, Surface};
use rustc_hash::FxHashMap;

use crate::brush::{Brush, Mode};
use crate::sheet::{Sheet, paint_of};
use crate::{Told, words};

const ACROSS: Vec3 = Vec3::new(-1.0, 1.0, 1.0);

/// A changed piece of the shown image, from its upper left.
#[derive(Clone, PartialEq, Eq)]
pub struct Patch {
    pub area: Area,
    pub rgba: Vec<u8>,
}

impl std::fmt::Debug for Patch {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Patch")
            .field("area", &self.area)
            .finish_non_exhaustive()
    }
}

struct Stroke {
    brush: Brush,
    /// How much of every touched texel is covered, and what it was before.
    covered: FxHashMap<u32, (f32, [u8; 4])>,
}

/// One layer of a painting, ready to be painted on by hand.
pub struct Easel {
    drawing: Drawing,
    material: ElementRef,
    layer: Key,
    slot: TextureSlot,
    stroke: Option<Stroke>,
}

impl std::fmt::Debug for Easel {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Easel")
            .field("material", &self.material)
            .field("layer", &self.layer)
            .finish_non_exhaustive()
    }
}

fn over(before: [u8; 4], color: Vec3, amount: f32) -> [u8; 4] {
    let [r, g, b, a] = before.map(|value| f32::from(value) / 255.0);
    let alpha = amount + a * (1.0 - amount);
    if alpha <= 0.0 {
        return [0; 4];
    }
    let mixed = (color * amount + Vec3::new(r, g, b) * a * (1.0 - amount)) / alpha;
    let color = mixed.extend(alpha).to_array();
    color.map(|value| (value.clamp(0.0, 1.0) * 255.0).round() as u8)
}

fn erased(before: [u8; 4], amount: f32) -> [u8; 4] {
    let [r, g, b, a] = before;
    [r, g, b, (f32::from(a) * (1.0 - amount)).round() as u8]
}

/// The surface a painting of a material covers, or would cover.
pub fn surface(document: &Document, material: &ElementRef, uv: Option<Key>) -> Told<Surface> {
    let canvas = Canvas::plain(document, material, uv);
    canvas.map(Surface::new).map_err(words)
}

impl Easel {
    /// Puts a layer of a painting up. `slot` is the image that is shown.
    pub fn new(
        compute: &Compute,
        document: &Document,
        material: &ElementRef,
        layer: &Key,
        slot: TextureSlot,
    ) -> Told<Easel> {
        let paint = paint_of(document, material)?;
        let canvas = Canvas::new(document, material, paint).map_err(words)?;
        let home = &material.scope;
        let drawing = Drawing::new(canvas, compute, document, home, paint, layer).map_err(words)?;
        Ok(Easel {
            drawing,
            material: material.clone(),
            layer: layer.clone(),
            slot,
            stroke: None,
        })
    }

    #[must_use]
    pub fn size(&self) -> u32 {
        self.drawing.size()
    }

    /// The surface that is painted.
    #[must_use]
    pub fn surface(&self) -> Surface {
        self.drawing.surface()
    }

    /// The whole shown image.
    #[must_use]
    pub fn picture(&self) -> Vec<u8> {
        let outputs = self.drawing.outputs();
        let shown = outputs.get(&self.slot).or(outputs.values().next());
        shown.map_or_else(Vec::new, |pixels| pixels.as_flattened().to_vec())
    }

    /// Starts a stroke.
    pub fn begin(&mut self, brush: Brush) {
        self.stroke = Some(Stroke {
            brush,
            covered: FxHashMap::default(),
        });
    }

    fn touch(&mut self, at: Vec3, normal: Vec3, pressure: f32, touched: &mut Vec<u32>) {
        let Some(stroke) = &mut self.stroke else {
            return;
        };
        let brush = stroke.brush;
        let radius = brush.radius_at(pressure).max(1e-6);
        let flow = brush.flow_at(pressure);
        for near in self.drawing.near(at, radius) {
            let amount =
                flow * brush.cover(near.distance / radius) * Brush::facing(near.normal.dot(normal));
            if amount <= 0.0 {
                continue;
            }
            let color = self.drawing.color(near.texel);
            let (covered, _) = stroke.covered.entry(near.texel).or_insert((0.0, color));
            *covered += (1.0 - *covered) * amount;
            touched.push(near.texel);
        }
    }

    /// Leaves dabs at places of the surface, each with its pressure.
    pub fn dab(&mut self, dabs: &[(Spot, f32)]) -> Told<Vec<Patch>> {
        let Some(brush) = self.stroke.as_ref().map(|stroke| stroke.brush) else {
            return Ok(Vec::new());
        };
        let mut touched = Vec::new();
        for (spot, pressure) in dabs {
            self.touch(spot.at, spot.normal, *pressure, &mut touched);
            if brush.is_mirrored {
                let (at, normal) = (spot.at * ACROSS, spot.normal * ACROSS);
                self.touch(at, normal, *pressure, &mut touched);
            }
        }
        touched.sort_unstable();
        touched.dedup();
        self.show(&touched)
    }

    /// Covers texels as much as the brush can.
    fn cover(&mut self, brush: Brush, texels: Vec<u32>) -> Told<Vec<Patch>> {
        let drawing = &self.drawing;
        let covered = texels
            .iter()
            .map(|&texel| (texel, (1.0, drawing.color(texel))));
        self.stroke = Some(Stroke {
            brush,
            covered: covered.collect(),
        });
        self.show(&texels)
    }

    /// Fills the chart of the UV map a spot is on, or the whole surface.
    pub fn fill(&mut self, brush: Brush, on: Option<&Spot>) -> Told<Vec<Patch>> {
        let texels = match on {
            Some(spot) => self.drawing.chart(spot),
            None => self.drawing.everywhere().collect(),
        };
        self.cover(brush, texels)
    }

    fn show(&mut self, touched: &[u32]) -> Told<Vec<Patch>> {
        let Some(stroke) = &self.stroke else {
            return Ok(Vec::new());
        };
        let brush = stroke.brush;
        let changes: Vec<(u32, [u8; 4])> = touched
            .iter()
            .filter_map(|texel| {
                let (covered, before) = stroke.covered.get(texel)?;
                let amount = covered * brush.opacity;
                let color = match brush.mode {
                    Mode::Paint => over(*before, brush.color, amount),
                    Mode::Erase => erased(*before, amount),
                };
                Some((*texel, color))
            })
            .collect();
        self.patched(&changes)
    }

    fn patched(&mut self, changes: &[(u32, [u8; 4])]) -> Told<Vec<Patch>> {
        let areas = self.drawing.draw(changes).map_err(words)?;
        let patch = |area| {
            let rgba = self.drawing.piece(self.slot, area)?;
            Some(Patch { area, rgba })
        };
        Ok(areas.into_iter().filter_map(patch).collect())
    }

    /// Takes the stroke under way back.
    pub fn cancel(&mut self) -> Told<Vec<Patch>> {
        let Some(stroke) = self.stroke.take() else {
            return Ok(Vec::new());
        };
        let before: Vec<(u32, [u8; 4])> = stroke
            .covered
            .into_iter()
            .map(|(texel, (_, before))| (texel, before))
            .collect();
        self.patched(&before)
    }

    /// Ends the stroke. Answers the layer when it changed.
    pub fn finish(&mut self) -> Option<Sheet> {
        let stroke = self.stroke.take()?;
        let mut covered = stroke.covered.iter();
        let is_changed = covered.any(|(texel, (_, before))| self.drawing.color(*texel) != *before);
        is_changed.then(|| Sheet {
            material: self.material.clone(),
            layer: self.layer.clone(),
            size: self.drawing.size(),
            drawn: self.drawing.drawn().to_vec(),
            outputs: self.drawing.outputs().clone(),
        })
    }

    /// The color the painting shows at a spot.
    #[must_use]
    pub fn color_at(&self, spot: &Spot) -> Option<Vec3> {
        let outputs = self.drawing.outputs();
        let pixels = outputs.get(&self.slot).or(outputs.values().next())?;
        let size = self.drawing.size();
        let place = |share: f32| ((share * size as f32) as u32).min(size - 1);
        let (x, y) = (place(spot.uv.x), place(1.0 - spot.uv.y));
        let [r, g, b, _] = pixels.get((y * size + x) as usize)?;
        Some(Vec3::new(f32::from(*r), f32::from(*g), f32::from(*b)) / 255.0)
    }
}
