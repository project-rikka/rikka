use rikka_nt_motion::{
    Way,
    area::{is_empty, overlap},
};

use crate::swapchain::Layer;

#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct Placement {
    pub(super) way: Way,
    pub(super) clip: [f32; 4],
    pub(super) opacity: f32,
}

impl Placement {
    pub(super) fn layer(
        &self,
        surface: u32,
        [width, height]: [u32; 2],
        room: [u32; 2],
        is_above_children: bool,
    ) -> Option<Layer> {
        let whole = [0.0, 0.0, width as f32, height as f32];
        let area = self.way.apply_to(whole);
        let room = [0.0, 0.0, room[0] as f32, room[1] as f32];
        let seen = overlap(overlap(area, self.clip), room).map(f32::round);
        let area_len = [area[2] - area[0], area[3] - area[1]];
        if is_empty(seen) || self.opacity <= 0.0 || area_len.iter().any(|len| *len <= 0.0) {
            return None;
        }
        let source_of = |edge: usize| {
            let axis = edge % 2;
            let share = (seen[edge] - area[axis]) / area_len[axis];
            whole[axis + 2] * share.clamp(0.0, 1.0)
        };
        Some(Layer {
            surface,
            area: seen.map(|edge| edge as i32),
            source: [source_of(0), source_of(1), source_of(2), source_of(3)],
            opacity: self.opacity.min(1.0),
            is_above_children,
        })
    }
}
