use std::collections::{BTreeMap, BTreeSet};

use glam::Vec3;
use rikka_gpu::Compute;
use rikka_polymesh::GroupedIndices;
use rikka_rk3d::{Document, ElementRef, Key, Paint, PaintNode, Scope, TextureSlot};
use rustc_hash::FxHashMap;

use crate::bake::{Kiln, decoded, spread};
use crate::canvas::Canvas;
use crate::error::{Error, Result};
use crate::margin::Margin;
use crate::surface::{Spot, Surface};
use crate::texels::Texels;

/// Changed images are handed on in squares this wide.
const TILE: u32 = 128;

/// A painting kept ready while one of the images it reads is drawn on, texel by texel.
pub struct Drawing {
    canvas: Canvas,
    texels: Texels,
    margin: Margin,
    kiln: Kiln,
    image: ElementRef,
    size: u32,
    drawn: Vec<[u8; 4]>,
    outputs: BTreeMap<TextureSlot, Vec<[u8; 4]>>,
    by_facet: GroupedIndices,
    /// A ball around every triangle.
    balls: Vec<(Vec3, f32)>,
}

/// A texel near a place of the surface.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Near {
    pub texel: u32,
    pub distance: f32,
    pub normal: Vec3,
}

/// A piece of the images, from their upper left.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Area {
    pub origin: [u32; 2],
    pub extent: [u32; 2],
}

impl Area {
    fn places(self, size: u32) -> impl Iterator<Item = u32> {
        let [x, y] = self.origin;
        let [width, height] = self.extent;
        (y..y + height).flat_map(move |row| (x..x + width).map(move |column| row * size + column))
    }
}

impl std::fmt::Debug for Drawing {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Drawing")
            .field("image", &self.image)
            .field("size", &self.size)
            .finish_non_exhaustive()
    }
}

impl Drawing {
    /// Makes the image that the node `layer` shows ready for drawing on. It is as large as the
    /// painting from now on.
    pub fn new(
        canvas: Canvas,
        compute: &Compute,
        document: &Document,
        home: &Scope,
        paint: &Paint,
        layer: &Key,
    ) -> Result<Drawing> {
        let Some(PaintNode::Image { image, .. }) = paint.nodes.get(layer) else {
            return Err(Error::BrokenNode(layer.clone()));
        };
        let size = paint.size;
        let held = decoded(document, home, image)?;
        let is_fitting = (held.width, held.height) == (size, size);
        let drawn: Vec<[u8; 4]> = match is_fitting {
            true => held.rgba,
            false => {
                let pixels = held.pixels();
                let share = |at: u32| (at as f32 + 0.5) / size as f32;
                let place = |place: u32| {
                    pixels.sample(glam::Vec2::new(
                        share(place % size),
                        1.0 - share(place / size),
                    ))
                };
                (0..size * size).map(place).collect()
            }
        };
        let kiln = Kiln::new(
            &canvas,
            compute,
            document,
            home,
            paint,
            Some((image, size, &drawn)),
        )?;
        let mut texels = Texels::new(&canvas, size);
        texels.look(&canvas, kiln.watchers());
        let margin = Margin::new(&texels.places, size);
        let painted = kiln.fire(&texels.texels)?;
        let outputs = paint
            .outputs
            .keys()
            .zip(painted)
            .map(|(slot, painted)| (*slot, spread(&texels, &margin, &painted, size)))
            .collect();
        let owners = texels.owners.iter().enumerate();
        let by_facet = GroupedIndices::build(
            canvas.triangles.len(),
            owners.map(|(texel, owner)| (*owner, texel as u32)),
        );
        let balls = canvas
            .triangles
            .iter()
            .map(|facet| {
                let middle = facet.positions.iter().sum::<Vec3>() / 3.0;
                let reach = facet.positions.iter().map(|at| at.distance(middle));
                (middle, reach.fold(0.0, f32::max))
            })
            .collect();
        Ok(Drawing {
            image: image.clone(),
            canvas,
            texels,
            margin,
            kiln,
            size,
            drawn,
            outputs,
            by_facet,
            balls,
        })
    }

    #[must_use]
    pub fn size(&self) -> u32 {
        self.size
    }

    /// The image that is drawn on.
    #[must_use]
    pub fn drawn(&self) -> &[[u8; 4]] {
        &self.drawn
    }

    /// Every image the painting makes, as it is now.
    #[must_use]
    pub fn outputs(&self) -> &BTreeMap<TextureSlot, Vec<[u8; 4]>> {
        &self.outputs
    }

    /// The color a texel of the drawn image has.
    #[must_use]
    pub fn color(&self, texel: u32) -> [u8; 4] {
        self.drawn[self.texels.places[texel as usize] as usize]
    }

    /// The texels within a ball.
    #[must_use]
    pub fn near(&self, at: Vec3, radius: f32) -> Vec<Near> {
        let mut found = Vec::new();
        for (facet, (middle, reach)) in self.balls.iter().enumerate() {
            if middle.distance_squared(at) > (reach + radius) * (reach + radius) {
                continue;
            }
            for &texel in self.by_facet.get(facet) {
                let held = &self.texels.texels[texel as usize];
                let distance = Vec3::from_array(held.position).distance(at);
                if distance <= radius {
                    found.push(Near {
                        texel,
                        distance,
                        normal: Vec3::from_array(held.normal),
                    });
                }
            }
        }
        found
    }

    /// The texels of the chart of the UV map a spot is on.
    #[must_use]
    pub fn chart(&self, spot: &Spot) -> Vec<u32> {
        let mut corners: FxHashMap<(u32, u32, [u32; 2]), Vec<u32>> = FxHashMap::default();
        let names = |facet: u32| {
            let held = &self.canvas.triangles[facet as usize];
            let bits = held.uvs.map(|uv| uv.to_array().map(f32::to_bits));
            [0, 1, 2].map(|at| (held.name.part, held.name.points[at], bits[at]))
        };
        let count = self.canvas.triangles.len() as u32;
        for facet in 0..count {
            for name in names(facet) {
                corners.entry(name).or_default().push(facet);
            }
        }
        let mut is_in = vec![false; count as usize];
        let mut waiting = vec![spot.facet];
        is_in[spot.facet as usize] = true;
        let mut texels = Vec::new();
        while let Some(facet) = waiting.pop() {
            texels.extend_from_slice(self.by_facet.get(facet as usize));
            for next in names(facet).iter().flat_map(|name| &corners[name]) {
                if !std::mem::replace(&mut is_in[*next as usize], true) {
                    waiting.push(*next);
                }
            }
        }
        texels
    }

    /// Every texel of the surface.
    pub fn everywhere(&self) -> impl Iterator<Item = u32> + use<> {
        0..self.texels.texels.len() as u32
    }

    /// Gives texels of the drawn image other colors and works the painting out again there.
    /// Answers which pieces of the images changed.
    pub fn draw(&mut self, changes: &[(u32, [u8; 4])]) -> Result<Vec<Area>> {
        let areas = self.touched(changes);
        if areas.is_empty() {
            return Ok(areas);
        }
        for (texel, color) in changes {
            self.drawn[self.texels.places[*texel as usize] as usize] = *color;
        }
        let size = self.size;
        let every = || areas.iter().flat_map(|area| area.places(size));
        self.margin.refresh(&mut self.drawn, every());
        let pieces: Vec<(Area, Vec<u8>)> = areas
            .iter()
            .map(|area| (*area, cut(&self.drawn, size, *area)))
            .collect();
        self.kiln.redraw(&self.image, &pieces)?;
        let texels: Vec<_> = changes
            .iter()
            .map(|(texel, _)| self.texels.texels[*texel as usize])
            .collect();
        let painted = self.kiln.fire(&texels)?;
        for (output, painted) in self.outputs.values_mut().zip(painted) {
            for ((texel, _), pixel) in changes.iter().zip(painted) {
                output[self.texels.places[*texel as usize] as usize] = pixel;
            }
            self.margin.refresh(output, every());
        }
        Ok(areas)
    }

    /// The pixels of a piece of one of the images.
    #[must_use]
    pub fn piece(&self, slot: TextureSlot, area: Area) -> Option<Vec<u8>> {
        Some(cut(self.outputs.get(&slot)?, self.size, area))
    }

    /// The tiles that show changed texels, or carry their colors over a gap.
    fn touched(&self, changes: &[(u32, [u8; 4])]) -> Vec<Area> {
        let reach = Margin::reach();
        let last = self.size - 1;
        let mut tiles: BTreeSet<[u32; 2]> = BTreeSet::new();
        for (texel, _) in changes {
            let place = self.texels.places[*texel as usize];
            let (x, y) = (place % self.size, place / self.size);
            let ends = |at: u32| {
                [
                    at.saturating_sub(reach) / TILE,
                    (at + reach).min(last) / TILE,
                ]
            };
            for row in ends(y) {
                tiles.extend(ends(x).map(|column| [column, row]));
            }
        }
        let area = |tile: [u32; 2]| {
            let origin = tile.map(|at| at * TILE);
            Area {
                origin,
                extent: origin.map(|at| TILE.min(self.size - at)),
            }
        };
        tiles.into_iter().map(area).collect()
    }

    /// The surface that is painted.
    #[must_use]
    pub fn surface(&self) -> Surface {
        Surface::new(self.canvas.clone())
    }
}

fn cut(pixels: &[[u8; 4]], size: u32, area: Area) -> Vec<u8> {
    let places = area.places(size);
    places.flat_map(|place| pixels[place as usize]).collect()
}
