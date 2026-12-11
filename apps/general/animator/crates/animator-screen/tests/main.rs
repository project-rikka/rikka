mod framing;
mod size;
mod slots;
mod suggest;
mod surface;
mod timing;

use glam::Vec2;

fn close(one: Vec2, two: Vec2) -> bool {
    (one - two).abs().max_element() < 1e-4
}
