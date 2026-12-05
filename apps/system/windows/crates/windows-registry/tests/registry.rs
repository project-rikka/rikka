use std::os::unix::fs::MetadataExt as _;

use windows_registry::{Error, HiveFile, KeyPath, RegFile, Registry, RootKey, Value};

use crate::support::{edit_time, fixture, prefix};

#[test]
fn routes_root_keys_to_hive_files() {
    let folder = prefix();
    let mut registry = Registry::load(folder.path()).expect("loads");
    registry.set_edit_time(edit_time());
    let cases = [
        (
            RootKey::CurrentUser,
            "Software\\Rikka",
            HiveFile::User,
            "Software\\Rikka",
        ),
        (
            RootKey::LocalMachine,
            "Software\\Rikka",
            HiveFile::System,
            "Software\\Rikka",
        ),
        (
            RootKey::Users,
            ".Default\\Software\\Rikka",
            HiveFile::UserDefault,
            "Software\\Rikka",
        ),
        (
            RootKey::Users,
            "S-1-5-21-0-0-0-1000\\Software\\Rikka",
            HiveFile::User,
            "Software\\Rikka",
        ),
        (
            RootKey::ClassesRoot,
            ".rikka",
            HiveFile::System,
            "Software\\Classes\\.rikka",
        ),
    ];
    for (index, (root, path, file, stored)) in cases.into_iter().enumerate() {
        let name = format!("Case{index}");
        let key = KeyPath::new(root, path);
        registry
            .set_value(&key, &name, "set")
            .expect("inside hives");
        assert_eq!(
            registry.hive(file).value(stored, &name),
            Some(Value::String("set".into())),
            "{key}"
        );
        assert_eq!(
            registry.value(&key, &name),
            Some(Value::String("set".into()))
        );
    }
}

#[test]
fn follows_symbolic_link_keys() {
    let folder = prefix();
    let mut registry = Registry::load(folder.path()).expect("loads");
    let options = KeyPath::parse("HKLM\\System\\CurrentControlSet\\Control\\ProductOptions")
        .expect("valid key");
    assert_eq!(
        registry.value(&options, "ProductType"),
        Some(Value::String("WinNT".into()))
    );
    registry
        .set_value(&options, "ProductType", "ServerNT")
        .expect("inside hives");
    let system = registry.hive(HiveFile::System);
    assert_eq!(
        system.value(
            "System\\ControlSet001\\Control\\ProductOptions",
            "ProductType"
        ),
        Some(Value::String("ServerNT".into()))
    );
    assert!(!system.contains_key("System\\CurrentControlSet\\Control"));
    assert!(system.is_link("System\\CurrentControlSet"));
}

#[test]
fn saves_only_modified_hives() {
    let folder = prefix();
    let inode = |file: HiveFile| {
        std::fs::metadata(folder.path().join(file.file_name()))
            .expect("hive exists")
            .ino()
    };
    let system = inode(HiveFile::System);
    let mut registry = Registry::load(folder.path()).expect("loads");
    registry.set_edit_time(edit_time());
    let overrides = KeyPath::new(RootKey::CurrentUser, "Software\\Wine\\DllOverrides");
    registry
        .set_value(&overrides, "dxgi", "builtin")
        .expect("inside hives");
    assert!(registry.is_modified());
    registry.save().expect("saves");
    assert!(!registry.is_modified());
    assert_eq!(inode(HiveFile::System), system);
    let saved = std::fs::read(folder.path().join("user.reg")).expect("readable");
    let expected = String::from_utf8(fixture("user.reg"))
        .expect("utf-8")
        .replace("\"dxgi\"=\"native,builtin\"", "\"dxgi\"=\"builtin\"");
    assert_eq!(String::from_utf8(saved).expect("utf-8"), expected);
    let reloaded = Registry::load(folder.path()).expect("loads");
    assert_eq!(
        reloaded.value(&overrides, "DXGI"),
        Some(Value::String("builtin".into()))
    );
}

#[test]
fn import_routes_across_hives() {
    let folder = prefix();
    let mut registry = Registry::load(folder.path()).expect("loads");
    let file = RegFile::parse(&fixture("import_v5.reg")).expect("parses");
    let imported = registry.import(&file);
    assert_eq!(imported.applied, 15);
    assert_eq!(
        imported.skipped,
        [
            KeyPath::new(RootKey::Users, "S-1-5-18\\Software"),
            KeyPath::new(RootKey::Users, "S-1-5-18\\Software"),
        ]
    );
    let system = registry.hive(HiveFile::System);
    assert_eq!(
        system.value("System\\ControlSet001\\Control\\Rikka", "Linked"),
        Some(Value::Dword(1))
    );
    assert_eq!(
        system.value("Software\\Classes\\.rikka", ""),
        Some(Value::String("Rikka.Document".into()))
    );
    assert!(!registry.hive(HiveFile::UserDefault).is_modified());
}

#[test]
fn refuses_keys_outside_hives_and_roots() {
    let folder = prefix();
    let mut registry = Registry::load(folder.path()).expect("loads");
    let outside = KeyPath::new(RootKey::Users, "S-1-5-18");
    assert!(matches!(
        registry.set_value(&outside, "v", 1_u32),
        Err(Error::OutsideHives(_))
    ));
    assert!(matches!(
        registry.delete_key(&KeyPath::new(RootKey::CurrentUser, "")),
        Err(Error::RootDeletion(_))
    ));
    assert!(matches!(
        KeyPath::parse("HKEY_NOWHERE\\x"),
        Err(Error::UnknownRootKey(_))
    ));
}
