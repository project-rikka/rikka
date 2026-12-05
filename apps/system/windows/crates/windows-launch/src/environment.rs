use std::collections::BTreeMap;
use std::ffi::{OsStr, OsString};
use std::os::unix::ffi::OsStrExt as _;

const WITHHELD: [&str; 12] = [
    "LD_PRELOAD",
    "LD_LIBRARY_PATH",
    "LD_AUDIT",
    "VK_ICD_FILENAMES",
    "VK_ADD_DRIVER_FILES",
    "__EGL_VENDOR_LIBRARY_DIRS",
    "XDG_ACTIVATION_TOKEN",
    "DESKTOP_STARTUP_ID",
    "XDG_CONFIG_HOME",
    "XDG_DATA_HOME",
    "XDG_CACHE_HOME",
    "XDG_STATE_HOME",
];

const WITHHELD_PREFIXES: [&str; 13] = [
    "RIKKA_",
    "WINE",
    "PROTON_",
    "STEAM_COMPAT_",
    "STEAM_RUNTIME",
    "STEAM_LINUX_RUNTIME",
    "PRESSURE_VESSEL_",
    "UMU_",
    "MANGOHUD",
    "DXVK_",
    "VKD3D_",
    "SteamAppId",
    "SteamGameId",
];

pub(crate) type Environment = BTreeMap<OsString, OsString>;

pub(crate) fn scrub(parent: impl IntoIterator<Item = (OsString, OsString)>) -> Environment {
    parent
        .into_iter()
        .filter(|(name, _)| !withheld(name))
        .collect()
}

fn withheld(name: &OsStr) -> bool {
    let bytes = name.as_bytes();
    WITHHELD
        .iter()
        .chain(&rikka_gpu_drivers::SELECTION_ENV)
        .any(|withheld| withheld.as_bytes() == bytes)
        || WITHHELD_PREFIXES
            .iter()
            .any(|prefix| bytes.starts_with(prefix.as_bytes()))
}
