use glam::{Vec2, Vec3};
use rikka_gpu::texture::TextureId;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum PictureFit {
    #[default]
    Fill,
    Fit,
    Stretch,
}

impl PictureFit {
    #[must_use]
    pub fn scale(self, picture: Vec2, frame: Vec2) -> Vec2 {
        let sized = picture.min_element() > 0.0 && frame.min_element() > 0.0;
        if self == Self::Stretch || !sized {
            return Vec2::ONE;
        }
        let ratio = (picture.x / picture.y) / (frame.x / frame.y);
        let wider = ratio > 1.0;
        match (self, wider) {
            (Self::Fill, true) | (Self::Fit, false) => Vec2::new(1.0 / ratio, 1.0),
            (Self::Fill, false) | (Self::Fit, true) => Vec2::new(1.0, ratio),
            (Self::Stretch, _) => Vec2::ONE,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct BackgroundPicture {
    pub texture: TextureId,
    pub color: Vec3,
    pub fit: PictureFit,
}
