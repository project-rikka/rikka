use windows_registry::{Error, KeyPath, Operation, RegFile, RootKey, Value};

use crate::support::{fixture, hive};

fn key(root: RootKey, path: &str) -> KeyPath {
    KeyPath::new(root, path)
}

fn set(root: RootKey, path: &str, name: &str, value: Value) -> Operation {
    Operation::SetValue {
        key: key(root, path),
        name: name.to_owned(),
        value,
    }
}

#[test]
fn parses_unicode_reg_file() {
    let file = RegFile::parse(&fixture("import_v5.reg")).expect("parses");
    let imported = "Software\\Rikka\\Imported";
    let expected = [
        Operation::CreateKey(key(RootKey::CurrentUser, "Software\\Wine\\DllOverrides")),
        Operation::DeleteValue {
            key: key(RootKey::CurrentUser, "Software\\Wine\\DllOverrides"),
            name: "d3d11".into(),
        },
        set(
            RootKey::CurrentUser,
            "Software\\Wine\\DllOverrides",
            "d3d9",
            Value::String("native".into()),
        ),
        Operation::DeleteKey(key(RootKey::CurrentUser, "Software\\Rikka\\Binary")),
        Operation::CreateKey(key(RootKey::CurrentUser, imported)),
        set(
            RootKey::CurrentUser,
            imported,
            "",
            Value::String("default value".into()),
        ),
        set(
            RootKey::CurrentUser,
            imported,
            "Path",
            Value::ExpandString("%SystemRoot%".into()),
        ),
        set(
            RootKey::CurrentUser,
            imported,
            "List",
            Value::MultiString(vec!["a".into(), "b".into()]),
        ),
        set(RootKey::CurrentUser, imported, "Count", Value::Dword(42)),
        set(RootKey::CurrentUser, imported, "Big", Value::Qword(1)),
        set(
            RootKey::CurrentUser,
            imported,
            "Quoted",
            Value::String("say \"hi\"\\now".into()),
        ),
        Operation::CreateKey(key(
            RootKey::LocalMachine,
            "System\\CurrentControlSet\\Control\\Rikka",
        )),
        set(
            RootKey::LocalMachine,
            "System\\CurrentControlSet\\Control\\Rikka",
            "Linked",
            Value::Dword(1),
        ),
        Operation::CreateKey(key(RootKey::ClassesRoot, ".rikka")),
        set(
            RootKey::ClassesRoot,
            ".rikka",
            "",
            Value::String("Rikka.Document".into()),
        ),
        Operation::CreateKey(key(RootKey::Users, "S-1-5-18\\Software")),
        set(
            RootKey::Users,
            "S-1-5-18\\Software",
            "Elsewhere",
            Value::String("x".into()),
        ),
    ];
    assert_eq!(file.operations(), expected);
    let ignored: Vec<&str> = file
        .ignored()
        .iter()
        .map(|line| line.text.as_str())
        .collect();
    assert_eq!(ignored, ["\"Bad\"=dword:123456789"]);
}

#[test]
fn parses_ansi_reg_file() {
    let file = RegFile::parse(&fixture("import_v4.reg")).expect("parses");
    let key = "Software\\Rikka";
    assert_eq!(
        file.operations(),
        [
            Operation::CreateKey(KeyPath::new(RootKey::CurrentUser, key)),
            set(
                RootKey::CurrentUser,
                key,
                "Name",
                Value::String("café crème brûlée à la française".into()),
            ),
            set(
                RootKey::CurrentUser,
                key,
                "Ansi",
                Value::ExpandString("AB".into())
            ),
        ]
    );
}

#[test]
fn follows_regedit_line_rules() {
    let cases: [(&str, Vec<Operation>, usize); 6] = [
        (
            "[HKEY_CURRENT_USER\\A]\n\"v\"=hex:01,02,\\\n\n  ; note\n  03\n",
            vec![
                Operation::CreateKey(key(RootKey::CurrentUser, "A")),
                set(RootKey::CurrentUser, "A", "v", Value::Binary(vec![1, 2, 3])),
            ],
            0,
        ),
        (
            "[HKEY_CURRENT_USER\\A]\n\"v\"=hex:01,02 \\\n  03\n",
            vec![Operation::CreateKey(key(RootKey::CurrentUser, "A"))],
            2,
        ),
        (
            "[HKEY_CURRENT_USER\\A]\n\"v\"=dword:0000000a ; ten\n@=\"x\" ; comment\n",
            vec![
                Operation::CreateKey(key(RootKey::CurrentUser, "A")),
                set(RootKey::CurrentUser, "A", "v", Value::Dword(10)),
                set(RootKey::CurrentUser, "A", "", Value::String("x".into())),
            ],
            0,
        ),
        ("[HKCU\\A]\n\"v\"=\"x\"\n", Vec::new(), 1),
        (
            "[hkey_local_machine\\Software\\A]]\n\"v\"=\"a\\0b\"\n",
            vec![Operation::CreateKey(key(
                RootKey::LocalMachine,
                "Software\\A]",
            ))],
            1,
        ),
        (
            "[HKEY_CURRENT_USER\\A]\n[ HKEY_CURRENT_USER\\B]\n\"v\"=-\n",
            vec![
                Operation::CreateKey(key(RootKey::CurrentUser, "A")),
                Operation::DeleteValue {
                    key: key(RootKey::CurrentUser, "A"),
                    name: "v".into(),
                },
            ],
            1,
        ),
    ];
    for (body, expected, ignored) in cases {
        let text = format!("REGEDIT4\n\n{body}");
        let file = RegFile::parse(text.as_bytes()).expect("parses");
        assert_eq!(file.operations(), expected, "{body}");
        assert_eq!(file.ignored().len(), ignored, "{body}");
    }
}

#[test]
fn rejects_bad_headers_and_root_deletion() {
    for text in ["REGEDIT\n", "REGEDIT5\n"] {
        assert!(matches!(
            RegFile::parse(text.as_bytes()),
            Err(Error::UnsupportedVersion(_))
        ));
    }
    assert!(matches!(
        RegFile::parse(b"WINE REGISTRY Version 2\n"),
        Err(Error::NotRegFile)
    ));
    assert!(matches!(
        RegFile::parse(b"REGEDIT4\n[-HKEY_CURRENT_USER]\n"),
        Err(Error::InvalidDeletion { line: 2 })
    ));
}

#[test]
fn applies_import_onto_hive() {
    let mut user = hive("user.reg");
    let file = RegFile::parse(&fixture("import_v5.reg")).expect("parses");
    let imported = user.import(&file).expect("user hive has a base");
    assert_eq!(imported.applied, 11);
    assert_eq!(imported.skipped.len(), 6);
    assert_eq!(user.value("Software\\Wine\\DllOverrides", "d3d11"), None);
    assert_eq!(
        user.value("Software\\Wine\\DllOverrides", "d3d9"),
        Some(Value::String("native".into()))
    );
    assert!(!user.contains_key("Software\\Rikka\\Binary"));
    assert_eq!(
        user.value("Software\\Rikka\\Imported", "Count"),
        Some(Value::Dword(42))
    );
}
