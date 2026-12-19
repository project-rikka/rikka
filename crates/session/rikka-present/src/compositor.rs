use std::path::Path;

use rikka_gpu::GpuBuilder;
use rikka_wayland::{DeviceNumber, Display};

use crate::error::Result;

const DISPLAY_NAME: &str = "WAYLAND_DISPLAY";

pub fn follow_compositor(builder: GpuBuilder) -> GpuBuilder {
    match compositor_device() {
        Ok(Some(device)) => builder.presented_by(device.major, device.minor),
        Ok(None) => {
            tracing::debug!("compositor names no main device");
            builder
        }
        Err(error) => {
            tracing::warn!("failed to ask the compositor for its GPU: {error}");
            builder
        }
    }
}

fn compositor_device() -> Result<Option<DeviceNumber>> {
    let Some(name) = std::env::var_os(DISPLAY_NAME).filter(|name| !name.is_empty()) else {
        return Ok(None);
    };
    let display = Display::connect_to(Path::new(&name))?;
    Ok(rikka_wayland::main_device(&display)?)
}
