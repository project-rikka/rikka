use std::ffi::{CStr, OsStr};
use std::ops::Deref;

use nvml_wrapper::error::NvmlError;
use rikka_sync::Mutex;

use crate::untouched::return_zero_pages;

const SONAME: &str = "libnvidia-ml.so.1";

const NIXOS_DRIVER: &str = "/run/opengl-driver/lib/libnvidia-ml.so.1";

const LIBRARY: &CStr = c"libnvidia-ml.so";

static HOLDERS: Mutex<usize> = Mutex::new(0);

/// The NVIDIA management library, initialised for as long as this lives.
#[derive(Debug)]
pub struct Nvml {
    library: Option<nvml_wrapper::Nvml>,
}

impl Deref for Nvml {
    type Target = nvml_wrapper::Nvml;

    fn deref(&self) -> &Self::Target {
        self.library.as_ref().expect("library is open until drop")
    }
}

impl Drop for Nvml {
    fn drop(&mut self) {
        let mut holders = HOLDERS.lock();
        self.library = None;
        *holders -= 1;
    }
}

/// Loads and initialises the library.
///
/// Its initialisation writes zeros over about 20 MiB of tables for GPUs that are not there; the
/// first holder hands those pages back to the operating system before anyone else can use them.
pub fn load() -> Result<Nvml, NvmlError> {
    let mut holders = HOLDERS.lock();
    let library = open(SONAME).or_else(|missing| open(NIXOS_DRIVER).map_err(|_| missing))?;
    if *holders == 0 {
        return_zero_pages(LIBRARY);
    }
    *holders += 1;
    Ok(Nvml {
        library: Some(library),
    })
}

fn open(path: &str) -> Result<nvml_wrapper::Nvml, NvmlError> {
    nvml_wrapper::Nvml::builder()
        .lib_path(OsStr::new(path))
        .init()
}
