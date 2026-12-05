use windows_registry::{Arch, HiveFile, KeyPath, Registry, RootKey, Value};

use crate::error::{Error, Result};
use crate::metadata::{WindowsSettings, WindowsVersion};

const NT_CURRENT_VERSION: &str = "Software\\Microsoft\\Windows NT\\CurrentVersion";

const WINDOWS_CURRENT_VERSION: &str = "Software\\Microsoft\\Windows\\CurrentVersion";

const PRODUCT_OPTIONS: &str = "System\\CurrentControlSet\\Control\\ProductOptions";

const CONTROL_WINDOWS: &str = "System\\CurrentControlSet\\Control\\Windows";

const ENVIRONMENT: &str = "System\\CurrentControlSet\\Control\\Session Manager\\Environment";

const SOFTWARE: &str = "Software\\";

const WOW64_SOFTWARE: &str = "Software\\Wow6432Node\\";

const WINE_CONFIG: &str = "Software\\Wine";

const DLL_OVERRIDES: &str = "Software\\Wine\\DllOverrides";

const DESKTOP: &str = "Control Panel\\Desktop";

const LOG_PIXELS: &str = "LogPixels";

const NT_VERSION: &str = "6.3";

const MAJOR_VERSION: u32 = 10;

const MINOR_VERSION: u32 = 0;

struct Release {
    product_name: &'static str,
    build: &'static str,
    update_build_revision: u32,
}

impl WindowsVersion {
    fn release(self) -> Release {
        match self {
            WindowsVersion::Windows10 => Release {
                product_name: "Microsoft Windows 10",
                build: "19045",
                update_build_revision: 5796,
            },
            WindowsVersion::Windows11 => Release {
                product_name: "Microsoft Windows 11",
                build: "22000",
                update_build_revision: 588,
            },
        }
    }
}

pub(crate) fn validate(settings: &WindowsSettings) -> Result<()> {
    match settings
        .dll_overrides
        .keys()
        .find(|name| name.is_empty() || name.contains(['\\', '/']))
    {
        Some(name) => Err(Error::InvalidDllName(name.clone())),
        None => Ok(()),
    }
}

pub(crate) fn apply(
    registry: &mut Registry,
    wanted: &WindowsSettings,
    applied: &WindowsSettings,
) -> windows_registry::Result<()> {
    if let Some(version) = wanted.version {
        apply_version(registry, version)?;
    }
    let overrides = KeyPath::new(RootKey::CurrentUser, DLL_OVERRIDES);
    for (name, mode) in &wanted.dll_overrides {
        registry.set_value(&overrides, name, mode.as_registry_str())?;
    }
    for name in applied.dll_overrides.keys() {
        if !wanted.dll_overrides.contains_key(name) {
            registry.delete_value(&overrides, name)?;
        }
    }
    let desktop = KeyPath::new(RootKey::CurrentUser, DESKTOP);
    match (wanted.dpi, applied.dpi) {
        (Some(dpi), _) => registry.set_value(&desktop, LOG_PIXELS, dpi)?,
        (None, Some(_)) => {
            registry.delete_value(&desktop, LOG_PIXELS)?;
        }
        (None, None) => {}
    }
    Ok(())
}

fn apply_version(registry: &mut Registry, version: WindowsVersion) -> windows_registry::Result<()> {
    let release = version.release();
    let wow64 = registry.hive(HiveFile::System).arch() == Some(Arch::Win64);
    let nt_values: [(&str, Value); 8] = [
        ("CurrentVersion", NT_VERSION.into()),
        ("UBR", release.update_build_revision.into()),
        ("CurrentMajorVersionNumber", MAJOR_VERSION.into()),
        ("CurrentMinorVersionNumber", MINOR_VERSION.into()),
        ("CSDVersion", "".into()),
        ("CurrentBuild", release.build.into()),
        ("CurrentBuildNumber", release.build.into()),
        ("ProductName", release.product_name.into()),
    ];
    for key in machine_views(NT_CURRENT_VERSION, wow64) {
        for (name, value) in &nt_values {
            registry.set_value(&key, name, value.clone())?;
        }
    }
    for key in machine_views(WINDOWS_CURRENT_VERSION, wow64) {
        for name in ["VersionNumber", "SubVersionNumber", "ProductName"] {
            registry.delete_value(&key, name)?;
        }
    }
    let machine = |path: &str| KeyPath::new(RootKey::LocalMachine, path);
    registry.set_value(&machine(PRODUCT_OPTIONS), "ProductType", "WinNT")?;
    registry.set_value(&machine(CONTROL_WINDOWS), "CSDVersion", 0_u32)?;
    registry.set_value(&machine(ENVIRONMENT), "OS", "Windows_NT")?;
    registry.delete_value(&KeyPath::new(RootKey::CurrentUser, WINE_CONFIG), "Version")?;
    Ok(())
}

fn machine_views(path: &str, wow64: bool) -> Vec<KeyPath> {
    let native = KeyPath::new(RootKey::LocalMachine, path);
    match path.strip_prefix(SOFTWARE) {
        Some(rest) if wow64 => vec![
            native,
            KeyPath::new(RootKey::LocalMachine, &format!("{WOW64_SOFTWARE}{rest}")),
        ],
        _ => vec![native],
    }
}
