use std::path::Path;

use glam::{Vec2, Vec3};
use rikka_png::{Encoder, Layout, Level, Metadata, Pixels};

const SIDE: usize = 900;
const AMBIENT: f32 = 0.35;
const BACKGROUND: [u8; 3] = [24, 26, 32];
const BODY: Vec3 = Vec3::new(0.78, 0.74, 0.72);
const MARK: [u8; 3] = [255, 40, 40];
const MARK_RADIUS: i32 = 2;

pub(crate) struct View {
    pub(crate) right: Vec3,
    pub(crate) up: Vec3,
    pub(crate) centre: Vec3,
    pub(crate) span: f32,
}

impl View {
    fn toward(&self) -> Vec3 {
        self.right.cross(self.up)
    }

    fn project(&self, point: Vec3) -> Vec3 {
        let local = point - self.centre;
        let scale = SIDE as f32 / self.span;
        Vec3::new(
            0.5 * SIDE as f32 + local.dot(self.right) * scale,
            0.5 * SIDE as f32 - local.dot(self.up) * scale,
            local.dot(self.toward()),
        )
    }
}

pub(crate) struct Surface<'a> {
    pub(crate) positions: &'a [Vec3],
    pub(crate) triangles: &'a [[u32; 3]],
    pub(crate) colour: Vec3,
    pub(crate) two_sided: bool,
}

pub(crate) struct Picture {
    views: usize,
    colour: Vec<[u8; 3]>,
    depth: Vec<f32>,
}

impl Picture {
    pub(crate) fn new(views: usize) -> Picture {
        Picture {
            views,
            colour: vec![BACKGROUND; views * SIDE * SIDE],
            depth: vec![f32::MIN; views * SIDE * SIDE],
        }
    }

    pub(crate) fn body_colour() -> Vec3 {
        BODY
    }

    pub(crate) fn piece_colour(index: usize) -> Vec3 {
        let hue = (index as f32 * 0.618_034).fract() * 6.0;
        let ramp = |shift: f32| (((hue + shift) % 6.0 - 3.0).abs() - 1.0).clamp(0.0, 1.0);
        Vec3::new(ramp(0.0), ramp(4.0), ramp(2.0)) * 0.6 + 0.35
    }

    pub(crate) fn draw(&mut self, slot: usize, view: &View, surface: &Surface<'_>) {
        let light = (view.toward() + 0.35 * view.up + 0.25 * view.right).normalize();
        for triangle in surface.triangles {
            let [a, b, c] = triangle.map(|corner| surface.positions[corner as usize]);
            let normal = (b - a).cross(c - a).normalize_or_zero();
            let facing = normal.dot(view.toward());
            let lit = if surface.two_sided {
                normal.dot(light).abs()
            } else {
                normal.dot(light).max(0.0)
            };
            let shade = AMBIENT + (1.0 - AMBIENT) * lit;
            let tint = if surface.two_sided && facing < 0.0 {
                0.6
            } else {
                1.0
            };
            let colour = (surface.colour * shade * tint).clamp(Vec3::ZERO, Vec3::ONE) * 255.0;
            self.fill(
                slot,
                [a, b, c].map(|point| view.project(point)),
                [colour.x as u8, colour.y as u8, colour.z as u8],
            );
        }
    }

    pub(crate) fn strokes(
        &mut self,
        slot: usize,
        view: &View,
        positions: &[Vec3],
        segments: &[[u32; 2]],
        colour: Vec3,
    ) {
        let colour = (colour * 255.0).clamp(Vec3::ZERO, Vec3::splat(255.0));
        let colour = [colour.x as u8, colour.y as u8, colour.z as u8];
        for segment in segments {
            let [from, to] = segment.map(|end| view.project(positions[end as usize]));
            let steps = (to - from)
                .truncate()
                .length()
                .ceil()
                .clamp(1.0, 4.0 * SIDE as f32) as u32;
            for step in 0..=steps {
                let at = from.lerp(to, step as f32 / steps as f32);
                for (dx, dy) in [(0, 0), (1, 0), (0, 1), (1, 1)] {
                    let (x, y) = (at.x as i32 + dx, at.y as i32 + dy);
                    if !(0..SIDE as i32).contains(&x) || !(0..SIDE as i32).contains(&y) {
                        continue;
                    }
                    let index = self.index(slot, x as usize, y as usize);
                    if at.z > self.depth[index] {
                        self.depth[index] = at.z;
                        self.colour[index] = colour;
                    }
                }
            }
        }
    }

    pub(crate) fn mark(&mut self, slot: usize, view: &View, points: &[Vec3]) {
        for point in points {
            let at = view.project(*point);
            for dy in -MARK_RADIUS..=MARK_RADIUS {
                for dx in -MARK_RADIUS..=MARK_RADIUS {
                    let (x, y) = (at.x as i32 + dx, at.y as i32 + dy);
                    if (0..SIDE as i32).contains(&x) && (0..SIDE as i32).contains(&y) {
                        let index = self.index(slot, x as usize, y as usize);
                        self.colour[index] = MARK;
                    }
                }
            }
        }
    }

    pub(crate) fn save(&self, path: &Path) {
        let bytes: Vec<u8> = self.colour.iter().flatten().copied().collect();
        let mut out = Vec::new();
        Encoder::new(Level::default())
            .encode(
                Pixels {
                    width: (self.views * SIDE) as u32,
                    height: SIDE as u32,
                    layout: Layout::Rgb8,
                    bytes: &bytes,
                },
                &Metadata::default(),
                &mut out,
            )
            .expect("the picture encodes");
        std::fs::write(path, out).expect("the picture is written");
    }

    fn index(&self, slot: usize, x: usize, y: usize) -> usize {
        y * self.views * SIDE + slot * SIDE + x
    }

    fn fill(&mut self, slot: usize, [a, b, c]: [Vec3; 3], colour: [u8; 3]) {
        let (pa, pb, pc) = (a.truncate(), b.truncate(), c.truncate());
        let area = (pb - pa).perp_dot(pc - pa);
        if area.abs() < 1.0e-6 {
            return;
        }
        let low = pa.min(pb).min(pc).floor().max(Vec2::ZERO);
        let high = pa
            .max(pb)
            .max(pc)
            .ceil()
            .min(Vec2::splat(SIDE as f32 - 1.0));
        if low.cmpgt(high).any() {
            return;
        }
        for y in low.y as usize..=high.y as usize {
            for x in low.x as usize..=high.x as usize {
                let p = Vec2::new(x as f32 + 0.5, y as f32 + 0.5);
                let wa = (pb - p).perp_dot(pc - p) / area;
                let wb = (pc - p).perp_dot(pa - p) / area;
                let wc = 1.0 - wa - wb;
                if wa < 0.0 || wb < 0.0 || wc < 0.0 {
                    continue;
                }
                let depth = wa * a.z + wb * b.z + wc * c.z;
                let index = self.index(slot, x, y);
                if depth > self.depth[index] {
                    self.depth[index] = depth;
                    self.colour[index] = colour;
                }
            }
        }
    }
}
