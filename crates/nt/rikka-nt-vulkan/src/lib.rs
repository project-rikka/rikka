//! `vulkan-1.dll` for Windows programs: the Vulkan of the host with windows of
//! Windows to show pictures in and handles of Windows to share things by. It is
//! also a driver for programs that bring the loader of Vulkan along.

mod chain;
mod device;
mod driver;
mod fence_time;
mod fences;
mod guests;
mod handles;
mod host;
mod instance;
mod latency;
mod memory;
mod names;
mod sharing;
mod signals;
mod submit;
mod surface;
mod swapchain;

pub use driver::{vulkan_driver, vulkan_driver_files, vulkan_driver_values};
pub use host::vulkan_library;
