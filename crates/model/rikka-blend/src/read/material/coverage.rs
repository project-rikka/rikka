use std::ops::RangeInclusive;

use rikka_model_core::glam::Vec2;
use rikka_model_core::{
    Alpha, Image, ImageId, MaterialId, Mesh, Model, Sampler, Submesh, UvTransform, Wrap,
};
use rikka_parallel::Parallel;
use rustc_hash::FxHashMap;

const SOLID: u8 = 250;
const RGBA: usize = 4;
const ALPHA: usize = 3;
const MOST_ROWS: i64 = 1 << 26;

pub(super) fn make_solid_opaque(model: &mut Model, veiled: &[MaterialId]) {
    let mut by_image: FxHashMap<ImageId, Vec<(MaterialId, Sampler)>> = FxHashMap::default();
    for &material in veiled {
        if let Some(texture) = model.material(material).textures.base_color {
            let texture = model.texture(texture);
            let users = by_image.entry(texture.image).or_default();
            users.push((material, texture.sampler));
        }
    }
    let by_image: Vec<_> = by_image.into_iter().collect();
    let shared = &*model;
    let solid = Parallel::new().map(&by_image, |(image, users)| {
        let Some(holes) = Holes::of(shared.image(*image)) else {
            return Vec::new();
        };
        users
            .iter()
            .filter(|(material, sampler)| !shows_hole(shared, *material, *sampler, &holes))
            .map(|(material, _)| *material)
            .collect()
    });
    for material in solid.into_iter().flatten() {
        model.materials[material.index()].alpha = Alpha::Opaque;
    }
}

fn shows_hole(model: &Model, material: MaterialId, sampler: Sampler, holes: &Holes) -> bool {
    if holes.runs.is_empty() {
        return false;
    }
    let mut view = View {
        holes,
        wrap_u: sampler.wrap_u,
        wrap_v: sampler.wrap_v,
        transform: model.material(material).uv_transform,
        rows_left: MOST_ROWS,
    };
    model.meshes.iter().any(|mesh| {
        mesh.submeshes
            .iter()
            .filter(|submesh| submesh.material == Some(material))
            .any(|submesh| view.shows_hole(mesh, submesh))
    })
}

struct Run {
    start: i64,
    end: i64,
}

struct Holes {
    width: i64,
    height: i64,
    runs: Vec<Run>,
    row_ends: Vec<usize>,
}

impl Holes {
    fn of(image: &Image) -> Option<Holes> {
        let info = rikka_image::read(&image.bytes[..]).probe().ok()?;
        let mut holes = Holes {
            width: i64::from(info.width),
            height: i64::from(info.height),
            runs: Vec::new(),
            row_ends: Vec::new(),
        };
        if !info.has_alpha() {
            return Some(holes);
        }
        let picture = rikka_image::read(&image.bytes[..]).decode().ok()?;
        let (width, height) = picture.dimensions();
        holes.width = i64::from(width);
        holes.height = i64::from(height);
        for row in picture.rgba8().chunks_exact(width as usize * RGBA) {
            let mut start = None;
            for (x, texel) in (0..).zip(row.as_chunks::<RGBA>().0) {
                match (texel[ALPHA] < SOLID, start) {
                    (true, None) => start = Some(x),
                    (false, Some(first)) => {
                        holes.runs.push(Run {
                            start: first,
                            end: x,
                        });
                        start = None;
                    }
                    _ => {}
                }
            }
            if let Some(start) = start {
                holes.runs.push(Run {
                    start,
                    end: holes.width,
                });
            }
            holes.row_ends.push(holes.runs.len());
        }
        Some(holes)
    }

    fn meets(&self, row: i64, columns: RangeInclusive<i64>) -> bool {
        let row = row as usize;
        let first = match row {
            0 => 0,
            _ => self.row_ends[row - 1],
        };
        let runs = &self.runs[first..self.row_ends[row]];
        let next = runs.partition_point(|run| run.end <= *columns.start());
        runs.get(next)
            .is_some_and(|run| run.start <= *columns.end())
    }
}

struct View<'a> {
    holes: &'a Holes,
    wrap_u: Wrap,
    wrap_v: Wrap,
    transform: UvTransform,
    rows_left: i64,
}

impl View<'_> {
    fn shows_hole(&mut self, mesh: &Mesh, submesh: &Submesh) -> bool {
        let first = submesh.first_index as usize;
        let indices = &mesh.indices[first..first + submesh.index_count as usize];
        let uvs = &mesh.vertices.uvs;
        indices.as_chunks::<3>().0.iter().any(|triangle| {
            let corners = triangle.map(|vertex| {
                let uv = uvs.get(vertex as usize).copied();
                self.texel_at(uv.unwrap_or_default())
            });
            self.triangle_shows_hole(corners)
        })
    }

    fn texel_at(&self, uv: Vec2) -> Vec2 {
        let scaled = uv * self.transform.scale;
        let turned = Vec2::from_angle(-self.transform.rotation).rotate(scaled);
        (turned + self.transform.offset)
            * Vec2::new(self.holes.width as f32, self.holes.height as f32)
    }

    fn triangle_shows_hole(&mut self, corners: [Vec2; 3]) -> bool {
        let [a, b, c] = corners;
        if !(a.is_finite() && b.is_finite() && c.is_finite()) {
            return true;
        }
        let rows = centers(a.y.min(b.y).min(c.y), a.y.max(b.y).max(c.y));
        let height = rows.end().saturating_sub(*rows.start()).max(0);
        self.rows_left = self.rows_left.saturating_sub(height);
        if self.rows_left < 0 {
            return true;
        }
        let mut is_sampled = false;
        for row in rows {
            let Some(columns) = columns_at(corners, row as f32 + 0.5) else {
                continue;
            };
            if columns.is_empty() {
                continue;
            }
            is_sampled = true;
            if self.row_shows_hole(row, columns) {
                return true;
            }
        }
        if is_sampled {
            return false;
        }
        let middle = ((a + b + c) / 3.0).floor();
        let column = middle.x as i64;
        self.row_shows_hole(middle.y as i64, column..=column)
    }

    fn row_shows_hole(&self, row: i64, columns: RangeInclusive<i64>) -> bool {
        let width = self.holes.width;
        let row = wrapped(row, self.holes.height, self.wrap_v);
        let (first, last) = columns.into_inner();
        let (from, to) = (
            wrapped(first, width, self.wrap_u),
            wrapped(last, width, self.wrap_u),
        );
        let meets = |columns| self.holes.meets(row, columns);
        match self.wrap_u {
            Wrap::Clamp => meets(from..=to),
            Wrap::Repeat if last.saturating_sub(first) >= width - 1 => meets(0..=width - 1),
            Wrap::Repeat if from <= to => meets(from..=to),
            Wrap::Repeat => meets(from..=width - 1) || meets(0..=to),
            Wrap::Mirror => {
                let tile = first.div_euclid(width);
                match (last.div_euclid(width) - tile, tile.rem_euclid(2)) {
                    (0, _) => meets(from.min(to)..=from.max(to)),
                    (1, 0) => meets(from.min(to)..=width - 1),
                    (1, _) => meets(0..=from.max(to)),
                    _ => meets(0..=width - 1),
                }
            }
        }
    }
}

fn wrapped(texel: i64, size: i64, wrap: Wrap) -> i64 {
    match wrap {
        Wrap::Repeat => texel.rem_euclid(size),
        Wrap::Mirror => {
            let folded = texel.rem_euclid(size * 2);
            folded.min(size * 2 - 1 - folded)
        }
        Wrap::Clamp => texel.clamp(0, size - 1),
    }
}

fn centers(low: f32, high: f32) -> RangeInclusive<i64> {
    (low - 0.5).ceil() as i64..=(high - 0.5).floor() as i64
}

fn columns_at(corners: [Vec2; 3], y: f32) -> Option<RangeInclusive<i64>> {
    let [a, b, c] = corners;
    let mut low = f32::INFINITY;
    let mut high = f32::NEG_INFINITY;
    for (from, to) in [(a, b), (b, c), (c, a)] {
        if (from.y <= y) != (to.y <= y) {
            let x = from.x + (y - from.y) / (to.y - from.y) * (to.x - from.x);
            low = low.min(x);
            high = high.max(x);
        }
    }
    (low <= high).then(|| centers(low, high))
}
