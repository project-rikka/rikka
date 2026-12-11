use animator_look::world::rigid;
use rikka_model::glam::{Mat4, Vec3};
use rikka_renderer_3d::{Camera, perspective_reversed_infinite};

use crate::shot::NEAREST;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct CameraView {
    placement: Mat4,
    fov: f32,
}

impl CameraView {
    pub fn new(world: Mat4, fov_degrees: f32) -> Self {
        Self {
            placement: rigid(world),
            fov: fov_degrees.to_radians(),
        }
    }

    pub fn placement(&self) -> Mat4 {
        self.placement
    }

    pub fn eye(&self) -> Vec3 {
        self.placement.w_axis.truncate()
    }

    pub fn ahead(&self) -> Vec3 {
        self.placement.transform_vector3(Vec3::NEG_Z)
    }

    pub fn fov(&self) -> f32 {
        self.fov
    }

    pub fn view(&self) -> Mat4 {
        self.placement.inverse()
    }

    pub fn projection(&self, aspect: f32) -> Mat4 {
        perspective_reversed_infinite(self.fov, aspect, NEAREST)
    }

    pub fn camera(&self, aspect: f32) -> Camera {
        Camera::default()
            .view(self.view())
            .projection(self.projection(aspect))
    }

    pub fn frustum(&self, aspect: f32, depth: f32) -> [Vec3; 4] {
        let up = depth * (self.fov * 0.5).tan();
        let across = up * aspect;
        [
            Vec3::new(-across, up, -depth),
            Vec3::new(across, up, -depth),
            Vec3::new(across, -up, -depth),
            Vec3::new(-across, -up, -depth),
        ]
        .map(|corner| self.placement.transform_point3(corner))
    }
}
