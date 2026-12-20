//! Resolves the explicit DRM format modifier of a dmabuf shared with the implicit one
//! (`DRM_FORMAT_MOD_INVALID`), from the layout its kernel driver keeps for the buffer.
//!
//! Intel buffers resolve from their i915 tiling the way Mesa's own drivers import them, and
//! AMD buffers from their amdgpu tiling flags exactly as the kernel converts them for display.

mod amd;
mod drm;
mod intel;

use std::os::fd::{AsFd, BorrowedFd, OwnedFd};
use std::path::Path;

use rikka_sync::Mutex;

pub use amd::{AddrConfig, Amd, Buffer, Generation};

/// `DRM_FORMAT_MOD_LINEAR`.
pub const LINEAR: u64 = 0;

/// Why a resolution failed.
#[derive(Debug, thiserror::Error)]
pub enum Error {
    /// A kernel request failed.
    #[error("failed to {action}: {source}")]
    Kernel {
        /// What was asked of the kernel.
        action: &'static str,
        /// The kernel's answer.
        source: std::io::Error,
    },
    /// The buffer's layout has no explicit modifier this crate can name.
    #[error(transparent)]
    Unsupported(#[from] Unsupported),
}

/// A layout without an explicit modifier.
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
pub enum Unsupported {
    /// Compressed layouts need metadata planes an implicit buffer does not describe.
    #[error("compressed (DCC) layouts are not resolved")]
    Compressed,
    /// The amdgpu swizzle mode has no modifier.
    #[error("swizzle mode {0} has no modifier")]
    Swizzle(u32),
    /// The amdgpu array mode has no modifier.
    #[error("array mode {0} has no modifier")]
    ArrayMode(u32),
    /// The i915 tiling mode is unknown.
    #[error("tiling mode {0} is unknown")]
    Tiling(u32),
    /// The graphics IP version is unknown or ambiguous.
    #[error("graphics IP {major}.{minor} is not resolved")]
    Generation {
        /// Major IP version.
        major: u32,
        /// Minor IP version.
        minor: u32,
    },
}

/// Resolves implicit modifiers of dmabufs on one GPU.
#[derive(Debug)]
pub struct Resolver {
    device: OwnedFd,
    driver: Driver,
    importing: Mutex<()>,
}

#[derive(Debug)]
enum Driver {
    I915,
    Xe,
    Amdgpu(Amd),
}

impl Resolver {
    /// Opens `render_node` and learns its driver; `None` when the driver keeps no implicit
    /// layout this crate reads.
    pub fn open(render_node: &Path) -> Result<Option<Resolver>, Error> {
        let device = drm::open(render_node)?;
        let driver = match drm::driver(device.as_fd())?.as_str() {
            "i915" => Driver::I915,
            "xe" => Driver::Xe,
            "amdgpu" => Driver::Amdgpu(amd::query(device.as_fd())?),
            _ => return Ok(None),
        };
        Ok(Some(Resolver {
            device,
            driver,
            importing: Mutex::new(()),
        }))
    }

    /// The explicit modifier of `dmabuf`, whose first plane holds `bytes_per_pixel` bytes per
    /// texel. Buffers from another GPU resolve as linear, the only layout GPUs share implicitly.
    pub fn resolve(&self, dmabuf: BorrowedFd<'_>, bytes_per_pixel: u32) -> Result<u64, Error> {
        let device = self.device.as_fd();
        match &self.driver {
            Driver::Xe => Ok(LINEAR),
            Driver::I915 => {
                let _importing = self.importing.lock();
                let handle = drm::Handle::import(device, dmabuf)?;
                Ok(intel::tiling(device, &handle)?.modifier())
            }
            Driver::Amdgpu(amd) => {
                let _importing = self.importing.lock();
                let handle = drm::Handle::import(device, dmabuf)?;
                let buffer = amd::buffer(device, &handle, amd.generation(), bytes_per_pixel)?;
                Ok(amd.modifier(buffer)?)
            }
        }
    }
}

const fn vendor_modifier(vendor: u64, value: u64) -> u64 {
    (vendor << 56) | (value & 0x00ff_ffff_ffff_ffff)
}
