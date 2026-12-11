use glam::{Vec2, Vec3};

pub const FLAT_ENOUGH: f32 = 0.9;

const DEGENERATE: f32 = 1e-9;
const CANCELLED: f32 = 1e-4;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Corner {
    pub position: Vec3,
    pub uv: Vec2,
}

impl Corner {
    #[must_use]
    pub fn new(position: Vec3, uv: Vec2) -> Self {
        Self { position, uv }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Window {
    pub center: Vec3,
    pub half_right: Vec3,
    pub half_up: Vec3,
}

impl Window {
    #[must_use]
    pub fn aspect(&self) -> f32 {
        self.half_right.length() / self.half_up.length().max(DEGENERATE)
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Plane {
    pub center: Vec3,
    pub normal: Vec3,
    pub flatness: f32,
    pub depth: f32,
    pub window: Window,
}

impl Plane {
    #[must_use]
    pub fn reflect(&self, point: Vec3) -> Vec3 {
        point - self.normal * (2.0 * self.normal.dot(point - self.center))
    }

    #[must_use]
    pub fn is_flat(&self) -> bool {
        self.flatness >= FLAT_ENOUGH
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Surface {
    pub area: f32,
    pub aspect: f32,
    pub low: Vec3,
    pub high: Vec3,
    pub plane: Option<Plane>,
}

#[derive(Default)]
struct Sums {
    area: f32,
    vector_area: Vec3,
    centroid: Vec3,
    across: f32,
    along: f32,
    mapped: f32,
    right: Vec3,
    low: Option<Vec3>,
    high: Option<Vec3>,
    points: Vec<Vec3>,
}

impl Surface {
    #[must_use]
    pub fn measure(triangles: impl IntoIterator<Item = [Corner; 3]>) -> Option<Surface> {
        let mut sums = Sums::default();
        for [a, b, c] in triangles {
            sums.add(a, b, c);
        }
        sums.finish()
    }

    #[must_use]
    pub fn mirror(&self) -> Option<&Plane> {
        self.plane.as_ref().filter(|plane| plane.is_flat())
    }
}

impl Sums {
    fn add(&mut self, a: Corner, b: Corner, c: Corner) {
        for corner in [a, b, c] {
            let at = corner.position;
            self.low = Some(self.low.map_or(at, |low| low.min(at)));
            self.high = Some(self.high.map_or(at, |high| high.max(at)));
            self.points.push(at);
        }
        let edge_b = b.position - a.position;
        let edge_c = c.position - a.position;
        let crossed = edge_b.cross(edge_c) * 0.5;
        let area = crossed.length();
        if area <= DEGENERATE {
            return;
        }
        self.area += area;
        self.vector_area += crossed;
        self.centroid += (a.position + b.position + c.position) / 3.0 * area;
        let (du_b, dv_b) = (b.uv.x - a.uv.x, b.uv.y - a.uv.y);
        let (du_c, dv_c) = (c.uv.x - a.uv.x, c.uv.y - a.uv.y);
        let determinant = du_b * dv_c - du_c * dv_b;
        if determinant.abs() <= DEGENERATE {
            return;
        }
        let along_u = (edge_b * dv_c - edge_c * dv_b) / determinant;
        let along_v = (edge_c * du_b - edge_b * du_c) / determinant;
        self.across += along_u.length() * area;
        self.along += along_v.length() * area;
        self.mapped += area;
        self.right += along_u.normalize_or_zero() * area;
    }

    fn finish(self) -> Option<Surface> {
        let (low, high) = (self.low?, self.high?);
        if self.area <= DEGENERATE {
            return None;
        }
        let plane = self.plane();
        let mapped = (self.mapped > DEGENERATE && self.along > DEGENERATE)
            .then_some(self.across / self.along);
        let aspect = mapped
            .or_else(|| plane.map(|plane| plane.window.aspect()))
            .unwrap_or(1.0);
        Some(Surface {
            area: self.area,
            aspect,
            low,
            high,
            plane,
        })
    }

    fn plane(&self) -> Option<Plane> {
        let length = self.vector_area.length();
        if length <= self.area * CANCELLED {
            return None;
        }
        let normal = self.vector_area / length;
        let center = self.centroid / self.area;
        let along = self.right - normal * self.right.dot(normal);
        let right = match along.length() > DEGENERATE {
            true => along.normalize(),
            false => normal.any_orthonormal_vector(),
        };
        let up = normal.cross(right);
        let (mut low, mut high) = (Vec2::splat(f32::INFINITY), Vec2::splat(f32::NEG_INFINITY));
        let mut depth: f32 = 0.0;
        for point in &self.points {
            let offset = *point - center;
            let placed = Vec2::new(offset.dot(right), offset.dot(up));
            low = low.min(placed);
            high = high.max(placed);
            depth = depth.max(offset.dot(normal).abs());
        }
        let half = (high - low) * 0.5;
        if half.x <= DEGENERATE || half.y <= DEGENERATE {
            return None;
        }
        let middle = (high + low) * 0.5;
        Some(Plane {
            center,
            normal,
            flatness: length / self.area,
            depth,
            window: Window {
                center: center + right * middle.x + up * middle.y,
                half_right: right * half.x,
                half_up: up * half.y,
            },
        })
    }
}
