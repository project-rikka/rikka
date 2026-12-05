use std::collections::BTreeMap;

use windows_prefix::{DllMode, Error, WindowsSettings, WindowsVersion};
use windows_registry::{HiveFile, KeyPath, RootKey, Value};

use crate::support::{initialized, store};

const OVERRIDES: &str = "Software\\Wine\\DllOverrides";

fn text(value: &str) -> Option<Value> {
    Some(Value::String(value.to_owned()))
}

#[test]
fn settings_are_written_to_registry_and_recorded() {
    let store = store();
    let prefix = initialized(&store, "Settings");
    let lock = prefix.lock_exclusive().expect("locked");
    let wanted = WindowsSettings {
        version: Some(WindowsVersion::Windows11),
        dll_overrides: BTreeMap::from([
            ("d3d11".to_owned(), DllMode::NativeBuiltin),
            ("winmm".to_owned(), DllMode::Disabled),
        ]),
        dpi: Some(144),
    };
    lock.apply_settings(&wanted).expect("applied");
    let registry = lock.registry().expect("registry");
    let system = registry.hive(HiveFile::System);
    let user = registry.hive(HiveFile::User);
    for view in ["Software", "Software\\Wow6432Node"] {
        let key = format!("{view}\\Microsoft\\Windows NT\\CurrentVersion");
        assert_eq!(system.value(&key, "CurrentBuild"), text("22000"), "{view}");
        assert_eq!(
            system.value(&key, "ProductName"),
            text("Microsoft Windows 11")
        );
        assert_eq!(system.value(&key, "UBR"), Some(Value::Dword(588)));
        assert_eq!(
            system.value(&key, "CurrentMajorVersionNumber"),
            Some(Value::Dword(10))
        );
    }
    assert_eq!(
        system.value(
            "System\\ControlSet001\\Control\\ProductOptions",
            "ProductType"
        ),
        text("WinNT")
    );
    assert_eq!(
        system.value(
            "System\\ControlSet001\\Control\\Session Manager\\Environment",
            "OS"
        ),
        text("Windows_NT")
    );
    assert_eq!(user.value("Software\\Wine", "Version"), None);
    assert_eq!(user.value(OVERRIDES, "d3d11"), text("native,builtin"));
    assert_eq!(user.value(OVERRIDES, "winmm"), text(""));
    assert_eq!(user.value(OVERRIDES, "dxgi"), text("native"));
    assert_eq!(
        user.value("Control Panel\\Desktop", "LogPixels"),
        Some(Value::Dword(144))
    );
    assert_eq!(prefix.metadata().expect("metadata").settings, wanted);

    let narrowed = WindowsSettings {
        version: None,
        dll_overrides: BTreeMap::from([("d3d11".to_owned(), DllMode::Native)]),
        dpi: None,
    };
    lock.apply_settings(&narrowed).expect("applied");
    let registry = lock.registry().expect("registry");
    let user = registry.hive(HiveFile::User);
    assert_eq!(user.value(OVERRIDES, "d3d11"), text("native"));
    assert_eq!(user.value(OVERRIDES, "winmm"), None);
    assert_eq!(user.value(OVERRIDES, "dxgi"), text("native"));
    assert_eq!(user.value("Control Panel\\Desktop", "LogPixels"), None);
    assert_eq!(
        registry.hive(HiveFile::System).value(
            "Software\\Microsoft\\Windows NT\\CurrentVersion",
            "CurrentBuild"
        ),
        text("22000")
    );
}

#[test]
fn generic_values_and_validation() {
    let store = store();
    let prefix = initialized(&store, "Values");
    let lock = prefix.lock_exclusive().expect("locked");
    let key = KeyPath::new(RootKey::LocalMachine, "Software\\Rikka");
    lock.set_value(&key, "Installed", 1_u32).expect("set");
    assert_eq!(
        lock.registry().expect("registry").value(&key, "Installed"),
        Some(Value::Dword(1))
    );
    let invalid = WindowsSettings {
        dll_overrides: BTreeMap::from([("bad\\name".to_owned(), DllMode::Native)]),
        ..WindowsSettings::default()
    };
    assert!(matches!(
        lock.apply_settings(&invalid),
        Err(Error::InvalidDllName(_))
    ));

    let fresh = store.prefixes.create("Fresh").expect("created").prefix;
    let fresh_lock = fresh.lock_exclusive().expect("locked");
    assert!(matches!(
        fresh_lock.apply_settings(&WindowsSettings::default()),
        Err(Error::NotInitialized(_))
    ));
}
