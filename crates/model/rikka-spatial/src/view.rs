use glam::{Mat4, Vec2, Vec3, Vec4};

use crate::plane::{Frustum, Plane};

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Viewport {
    pub origin: Vec2,
    pub size: Vec2,
}

impl Viewport {
    pub const fn new(origin: Vec2, size: Vec2) -> Self {
        Self { origin, size }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum NdcY {
    Up,
    Down,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum NdcDepth {
    ZeroToOne,
    ReversedZeroToOne,
    MinusOneToOne,
}

impl NdcDepth {
    fn range(self) -> (f32, f32) {
        match self {
            NdcDepth::ZeroToOne | NdcDepth::ReversedZeroToOne => (0.0, 1.0),
            NdcDepth::MinusOneToOne => (-1.0, 1.0),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct ClipSpace {
    pub y: NdcY,
    pub depth: NdcDepth,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ScreenPoint {
    pub position: Vec2,
    pub depth: f32,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ScreenSegment {
    pub start: Vec2,
    pub end: Vec2,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct View {
    view_projection: Mat4,
    inverse: Mat4,
    viewport: Viewport,
    clip_space: ClipSpace,
}

impl View {
    pub fn new(view_projection: Mat4, viewport: Viewport, clip_space: ClipSpace) -> Option<Self> {
        let determinant = view_projection.determinant();
        if determinant == 0.0 || !determinant.is_finite() || viewport.size.min_element() <= 0.0 {
            return None;
        }
        let inverse = view_projection.inverse();
        inverse.is_finite().then_some(Self {
            view_projection,
            inverse,
            viewport,
            clip_space,
        })
    }

    pub fn view_projection(&self) -> Mat4 {
        self.view_projection
    }

    pub fn viewport(&self) -> Viewport {
        self.viewport
    }

    pub fn clip_space(&self) -> ClipSpace {
        self.clip_space
    }

    pub fn project(&self, point: Vec3) -> Option<ScreenPoint> {
        let clip = self.view_projection * point.extend(1.0);
        if clip.w <= 0.0 {
            return None;
        }
        let ndc = clip.truncate() / clip.w;
        Some(ScreenPoint {
            position: self.ndc_to_screen(Vec2::new(ndc.x, ndc.y)),
            depth: ndc.z,
        })
    }

    pub fn unproject(&self, screen: Vec2, depth: f32) -> Option<Vec3> {
        let ndc = self.screen_to_ndc(screen);
        let world = self.inverse * Vec4::new(ndc.x, ndc.y, depth, 1.0);
        if world.w == 0.0 {
            return None;
        }
        let point = world.truncate() / world.w;
        point.is_finite().then_some(point)
    }

    pub fn frustum(&self) -> Frustum {
        self.ndc_frustum(Vec2::splat(-1.0), Vec2::splat(1.0))
    }

    fn ndc_frustum(&self, low: Vec2, high: Vec2) -> Frustum {
        let matrix = self.view_projection;
        let (x, y, z, w) = (matrix.row(0), matrix.row(1), matrix.row(2), matrix.row(3));
        let (near, far) = self.clip_space.depth.range();
        let rows = [
            x - w * low.x,
            w * high.x - x,
            y - w * low.y,
            w * high.y - y,
            z - w * near,
            w * far - z,
        ];
        Frustum::new(rows.into_iter().filter_map(Plane::from_vec4))
    }

    fn screen_to_ndc(&self, screen: Vec2) -> Vec2 {
        let relative = (screen - self.viewport.origin) / self.viewport.size;
        let x = relative.x * 2.0 - 1.0;
        let y = match self.clip_space.y {
            NdcY::Down => relative.y * 2.0 - 1.0,
            NdcY::Up => 1.0 - relative.y * 2.0,
        };
        Vec2::new(x, y)
    }

    fn ndc_to_screen(&self, ndc: Vec2) -> Vec2 {
        let y = match self.clip_space.y {
            NdcY::Down => (ndc.y + 1.0) * 0.5,
            NdcY::Up => (1.0 - ndc.y) * 0.5,
        };
        self.viewport.origin + Vec2::new((ndc.x + 1.0) * 0.5, y) * self.viewport.size
    }
}
