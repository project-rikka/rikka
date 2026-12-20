mod animate;
pub mod indicator;
mod keyed;
mod passage;
mod track;
mod transition;
mod wipe;

pub use animate::Animatable;
pub use keyed::{advance, mark, reshape, roll, swap, through, unfold};
pub use rikka_animation::tokens::*;
pub use transition::{
    Edge, Transition, carried, carried_opacity, container_transform, drift, emerge, fade,
    fade_scale, fade_through, offset, pop, scale, shared_axis_x, shared_axis_y, shared_axis_z,
    slide, wipe,
};
pub use wipe::Wipe;
pub(crate) use wipe::revealed;

pub(crate) use animate::{Clock, Motions, motion_key};
pub(crate) use passage::Passage;
pub(crate) use transition::{EMERGED, POPPED, Pose};
