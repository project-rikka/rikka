//! The graphics kernel of Windows and the driver DirectX runs on, both on top
//! of Vulkan.

#![recursion_limit = "256"]

mod adapter;
mod allocation;
mod beat;
mod color;
mod composition;
mod described;
mod driver;
mod exported;
mod fences;
mod gpu;
mod kmt;
pub mod latency;
mod mapped;
mod ownership;
mod pace;
mod primary;
mod protection;
mod schedule;
mod services;
mod shared;
mod statistics;
mod swapchain;
mod video;

pub use adapter::AdapterDescription;
pub use beat::wait_for_beat;
pub use color::{ColorSpace, Coloring, Light, Mastering};
pub use composition::{taker_of_input, window_changed};
pub use described::ImageDescription;
pub use driver::{cubin, driver_libraries};
pub use exported::{ExportedImage, ImageMemory, Maker, Wanted, modifiers_of, render_node_of};
pub use fences::{Progress, SharedFence};
pub use mapped::MappedMemory;
pub use services::services;
pub use shared::{
    Backing, Held, Order, Place, Shareable, Shared, SharedMemory, SharedSignal, Turns,
};
pub use swapchain::{
    Covered, Frame, Layer, Mode, NextPicture, Pace, Picture, Screen, ShownWindow, render_node,
    screen, set_screen,
};
