use std::fmt::Write;
use std::os::fd::{AsRawFd, OwnedFd};
use std::path::Path;
use std::process::{Child, Command, Stdio};

use rikka_engine_protocol::{FORMATS_VARIABLE, RENDER_NODE_VARIABLE, SOCKET_VARIABLE};
use rikka_gpu_drivers::Drivers;
use rikka_picture::SharedGpu;
use rikka_sync::Mutex;
use rustix::io::{FdFlags, fcntl_setfd};

use crate::error::{Error, Result};
use crate::process::profile::ProfileFolder;
use crate::scrolling::toolkit_scroll_feature;

const SWITCHES: [&str; 7] = [
    "--no-startup-window",
    "--no-first-run",
    "--no-default-browser-check",
    "--disable-breakpad",
    "--hide-crash-restore-bubble",
    "--disable-blink-features=DocumentPictureInPictureAPI",
    "--disable-features=OptimizationHints,OptimizationGuideModelExecution,OptimizationTargetPrediction,HttpsFirstDialogUi",
];

const FEATURES: [&str; 3] = [
    "AcceleratedVideoDecodeLinuxGL",
    "VaapiOnNvidiaGPUs",
    "PdfUseSkiaRenderer",
];

const NVIDIA_PLANES_SHARE_BUFFER: (&str, &str) = ("NVD_SINGLE_BUFFER", "1");

static SPAWNING: Mutex<()> = Mutex::new(());

pub(crate) struct Launch<'a> {
    pub(crate) program: &'a Path,
    pub(crate) folder: &'a ProfileFolder,
    pub(crate) language: Option<&'a str>,
    pub(crate) socket: &'a OwnedFd,
    pub(crate) gpu: Option<&'a SharedGpu>,
}

pub(crate) fn launch(launch: &Launch<'_>) -> Result<Child> {
    let mut folder = std::ffi::OsString::from("--user-data-dir=");
    folder.push(launch.folder.path());
    let mut command = Command::new(launch.program);
    command
        .arg(folder)
        .arg(match launch.folder {
            ProfileFolder::Kept(_) => "--password-store=gnome-libsecret",
            ProfileFolder::Scratch(_) => "--password-store=basic",
        })
        .args(SWITCHES)
        .arg(format!(
            "--enable-features={},{}",
            FEATURES.join(","),
            toolkit_scroll_feature()
        ))
        .env(SOCKET_VARIABLE, launch.socket.as_raw_fd().to_string())
        .env(NVIDIA_PLANES_SHARE_BUFFER.0, NVIDIA_PLANES_SHARE_BUFFER.1)
        .stdin(Stdio::null());
    if let Some(language) = launch.language {
        command.arg(format!("--lang={language}"));
    }
    match launch
        .gpu
        .and_then(|gpu| Some((gpu, gpu.render_node_path()?)))
    {
        Some((gpu, node)) => {
            command
                .env(RENDER_NODE_VARIABLE, node)
                .env(FORMATS_VARIABLE, formats(gpu));
        }
        None => {
            command
                .env_remove(RENDER_NODE_VARIABLE)
                .env_remove(FORMATS_VARIABLE);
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
    fcntl_setfd(launch.socket, FdFlags::empty()).map_err(|error| Error::Spawn(error.into()))?;
    let spawned = command.spawn().map_err(Error::Spawn);
    fcntl_setfd(launch.socket, FdFlags::CLOEXEC).map_err(|error| Error::Spawn(error.into()))?;
    spawned
}

fn formats(gpu: &SharedGpu) -> String {
    let mut list = String::new();
    for format in &gpu.texture_formats {
        if !list.is_empty() {
            list.push(',');
        }
        let _ = write!(list, "{:x}:{:x}", format.fourcc, format.modifier);
    }
    list
}
