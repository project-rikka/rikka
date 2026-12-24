use glam::{Vec2, Vec4};

/// An image as pixels, whose color stays apart from its opacity.
#[derive(Clone, Copy)]
pub(crate) struct Pixels<'a> {
    pub(crate) width: u32,
    pub(crate) height: u32,
    pub(crate) rgba: &'a [[u8; 4]],
}

impl Pixels<'_> {
    fn at(&self, x: i64, y: i64) -> Vec4 {
        let x = x.clamp(0, i64::from(self.width) - 1) as usize;
        let y = y.clamp(0, i64::from(self.height) - 1) as usize;
        let [r, g, b, a] = self.rgba[y * self.width as usize + x].map(f32::from);
        Vec4::new(r * a / 255.0, g * a / 255.0, b * a / 255.0, a)
    }

    /// The color at a place of a UV map, mixed from the four texels around it.
    pub(crate) fn sample(&self, uv: Vec2) -> [u8; 4] {
        let extent = Vec2::new(self.width as f32, self.height as f32);
        let at = Vec2::new(uv.x, 1.0 - uv.y) * extent - 0.5;
        let low = at.floor();
        let share = at - low;
        let (x, y) = (low.x as i64, low.y as i64);
        let above = self.at(x, y).lerp(self.at(x + 1, y), share.x);
        let below = self.at(x, y + 1).lerp(self.at(x + 1, y + 1), share.x);
        let mixed = above.lerp(below, share.y);
        if mixed.w < 0.5 {
            return [0; 4];
        }
        let color = mixed.truncate() * 255.0 / mixed.w;
        color
            .extend(mixed.w)
            .to_array()
            .map(|value| value.round() as u8)
    }
}
