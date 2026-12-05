mod kernel;
mod manifest;
mod shipped;
mod system;

pub use shipped::Drivers;
pub use system::{VULKAN_SELECT_ENV, narrow_system};

pub const SELECTION_ENV: [&str; 5] = [
    VULKAN_SELECT_ENV,
    manifest::VULKAN_FILES_ENV,
    manifest::EGL_FILENAMES_ENV,
    shipped::GBM_BACKENDS_ENV,
    shipped::VA_DRIVERS_ENV,
];

fn extend_unique<T: PartialEq>(into: &mut Vec<T>, items: impl IntoIterator<Item = T>) {
    for item in items {
        if !into.contains(&item) {
            into.push(item);
        }
    }
}
