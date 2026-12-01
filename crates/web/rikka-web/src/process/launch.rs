use rikka_sync::Mutex;
use std::os::fd::{AsRawFd, OwnedFd};
use std::path::Path;
use std::process::{Child, Command, Stdio};

use rikka_gecko_protocol::display::{DISPLAY_VARIABLE, RENDER_NODE_VARIABLE};
use rikka_gpu_drivers::Drivers;
use rikka_picture::SharedGpu;
use rustix::io::{FdFlags, fcntl_setfd};

use crate::error::{Error, Result};

const CHANNEL: &str = "RIKKA_GECKO_CHANNEL";

const DRM_DEVICE: &str = "MOZ_DRM_DEVICE";

const WITHHELD: [&str; 10] = [
    "DISPLAY",
    "WAYLAND_DISPLAY",
    "WAYLAND_SOCKET",
    "DESKTOP_STARTUP_ID",
    "XDG_ACTIVATION_TOKEN",
    "GDK_BACKEND",
    "GDK_SCALE",
    "GDK_DPI_SCALE",
    "MOZ_ENABLE_WAYLAND",
    "MOZ_DISABLE_WAYLAND",
];

static SPAWNING: Mutex<()> = Mutex::new(());

pub(crate) struct Endpoints {
    pub(crate) channel: OwnedFd,
    pub(crate) display: OwnedFd,
}

pub(crate) fn launch(
    program: &Path,
    profile: &Path,
    endpoints: &Endpoints,
    gpu: Option<&SharedGpu>,
) -> Result<Child> {
    let mut command = Command::new(program);
    command
        .arg("--no-remote")
        .arg("--new-instance")
        .arg("--profile")
        .arg(profile)
        .env(CHANNEL, endpoints.channel.as_raw_fd().to_string())
        .env(DISPLAY_VARIABLE, endpoints.display.as_raw_fd().to_string())
        .env("MOZ_HEADLESS", "1")
        .stdin(Stdio::null());
    for variable in WITHHELD {
        command.env_remove(variable);
    }
    match gpu.and_then(SharedGpu::render_node_path) {
        Some(node) => {
            command
                .env(RENDER_NODE_VARIABLE, &node)
                .env(DRM_DEVICE, &node);
        }
        None => {
            command
                .env_remove(RENDER_NODE_VARIABLE)
                .env_remove(DRM_DEVICE);
        }
    }
    if let Some(drivers) = Drivers::shipped() {
        for (name, value) in drivers.environment() {
            match value {
                Some(value) => command.env(name, value),
                None => command.env_remove(name),
            };
        }
    }
    let _spawning = SPAWNING.lock();
    for fd in [&endpoints.channel, &endpoints.display] {
        fcntl_setfd(fd, FdFlags::empty()).map_err(|error| Error::Spawn(error.into()))?;
    }
    let spawned = command.spawn().map_err(Error::Spawn);
    for fd in [&endpoints.channel, &endpoints.display] {
        fcntl_setfd(fd, FdFlags::CLOEXEC).map_err(|error| Error::Spawn(error.into()))?;
    }
    spawned
}
