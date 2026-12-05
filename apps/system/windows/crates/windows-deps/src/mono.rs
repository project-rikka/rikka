use std::fs;
use std::io::ErrorKind;
use std::path::Path;

use windows_prefix::{ExclusiveLock, Prefix};
use windows_registry::{KeyPath, Registry, RootKey};

use crate::error::{Result, io};
use crate::extract::remove_if_present;

const UNINSTALL_KEYS: [&str; 2] = [
    "Software\\Microsoft\\Windows\\CurrentVersion\\Uninstall",
    "Software\\Wow6432Node\\Microsoft\\Windows\\CurrentVersion\\Uninstall",
];

const PRODUCT_PREFIX: &str = "Wine Mono";

const FRAMEWORK_KEYS: [&str; 4] = [
    "Software\\Microsoft\\NET Framework Setup\\NDP\\v3.5",
    "Software\\Microsoft\\NET Framework Setup\\NDP\\v4",
    "Software\\Wow6432Node\\Microsoft\\NET Framework Setup\\NDP\\v3.5",
    "Software\\Wow6432Node\\Microsoft\\NET Framework Setup\\NDP\\v4",
];

const MONO_MARKER: &[u8] = b"WINE_MONO_OVERRIDES";

const RUNTIME_LOADER: &str = "mscoree.dll";

pub(crate) const MSIEXEC: &str = "C:\\windows\\system32\\msiexec.exe";

pub(crate) fn products(registry: &Registry) -> Vec<String> {
    let mut products = Vec::new();
    for path in UNINSTALL_KEYS {
        let key = KeyPath::new(RootKey::LocalMachine, path);
        for product in registry.subkeys(&key) {
            let name = registry
                .value(&key.join(&product), "DisplayName")
                .and_then(|value| value.as_str().map(str::to_owned));
            if name.is_some_and(|name| name.starts_with(PRODUCT_PREFIX))
                && !products.contains(&product)
            {
                products.push(product);
            }
        }
    }
    products
}

pub(crate) fn clean_up(lock: &ExclusiveLock) -> Result<()> {
    lock.edit_registry(|registry| {
        for path in FRAMEWORK_KEYS {
            registry.delete_key(&KeyPath::new(RootKey::LocalMachine, path))?;
        }
        Ok(())
    })?;
    let prefix: &Prefix = lock.prefix();
    for folder in [prefix.system32(), prefix.syswow64()] {
        remove_mono_loader(&folder.join(RUNTIME_LOADER))?;
    }
    Ok(())
}

fn remove_mono_loader(path: &Path) -> Result<()> {
    let bytes = match fs::read(path) {
        Ok(bytes) => bytes,
        Err(error) if error.kind() == ErrorKind::NotFound => return Ok(()),
        Err(error) => return Err(io("read", path)(error)),
    };
    if bytes
        .windows(MONO_MARKER.len())
        .any(|window| window == MONO_MARKER)
    {
        remove_if_present(path)?;
    }
    Ok(())
}
