use glam::{Mat4, Quat, Vec2, Vec3};
use rikka_model_core::Bounds;
use rikka_renderer_3d::{Camera, orthographic_reversed};
use rikka_rk3d::PaintView;
use rikka_types::PixelSize;

const MARGIN: f32 = 1.08;
const AWAY: f32 = 50.0;

/// A flat view without perspective, so that lengths can be read off it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Shot {
    /// The viewer looks along the negative z of this turn.
    pub turn: Quat,
    pub center: Vec3,
    /// What the picture shows from bottom to top, in metres.
    pub height: f32,
    pub size: PixelSize,
}

impl Shot {
    /// Shows everything in a box.
    #[must_use]
    pub fn around(bounds: Bounds, turn: Quat, size: PixelSize) -> Shot {
        let span = bounds.transformed(Mat4::from_quat(turn.inverse())).size();
        let span = span.max(Vec3::splat(1e-3)) * MARGIN;
        Shot {
            turn,
            center: bounds.center(),
            height: span.y.max(span.x / size.aspect()),
            size,
        }
    }

    #[must_use]
    pub fn camera(&self) -> Camera {
        let eye = self.center + self.turn * Vec3::Z * AWAY;
        let half = Vec2::new(self.height * self.size.aspect(), self.height) * 0.5;
        Camera {
            view: Mat4::from_rotation_translation(self.turn, eye).inverse(),
            projection: orthographic_reversed(-half.x, half.x, -half.y, half.y, 0.1, AWAY * 2.0),
        }
    }

    /// How many metres one pixel shows.
    #[must_use]
    pub fn scale(&self) -> f32 {
        self.height / self.size.height as f32
    }

    /// The pixel that shows a place.
    #[must_use]
    pub fn pixel(&self, at: Vec3) -> Vec2 {
        let seen = self.turn.inverse() * (at - self.center) / self.scale();
        let half = Vec2::new(self.size.width as f32, self.size.height as f32) * 0.5;
        Vec2::new(half.x + seen.x, half.y - seen.y)
    }

    /// The place a pixel shows, on the plane through the center.
    #[must_use]
    pub fn place(&self, pixel: Vec2) -> Vec3 {
        let half = Vec2::new(self.size.width as f32, self.size.height as f32) * 0.5;
        let seen = Vec2::new(pixel.x - half.x, half.y - pixel.y) * self.scale();
        self.center + self.turn * seen.extend(0.0)
    }

    /// Whether a hung picture is seen straight from the front in this view.
    #[must_use]
    pub fn faces(&self, view: &PaintView) -> bool {
        (self.turn * Vec3::Z).dot(view.turn * Vec3::Z) > 0.9998
            && (self.turn * Vec3::Y).dot(view.turn * Vec3::Y) > 0.9998
    }
}
