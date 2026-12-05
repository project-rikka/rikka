use windows_registry::{Arch, Error, Hive, Value, ValueType};

use crate::support::{edit_time, fixture, hive};

const EMPTY_USER_HIVE: &[u8] =
    b"WINE REGISTRY Version 2\n;; All keys relative to \\\\User\\\\S-1-5-21-0-0-0-1000\n\n#arch=win64\n";

#[test]
fn fixtures_round_trip_byte_identical() {
    for name in ["system.reg", "user.reg", "userdef.reg", "quirks.reg"] {
        let bytes = fixture(name);
        assert_eq!(
            Hive::parse(&bytes).expect("parses").to_bytes(),
            bytes,
            "{name}"
        );
        let crlf = String::from_utf8(bytes)
            .expect("fixture is utf-8")
            .replace('\n', "\r\n")
            .into_bytes();
        assert_eq!(
            Hive::parse(&crlf).expect("parses").to_bytes(),
            crlf,
            "{name} with crlf"
        );
    }
}

#[test]
fn header_names_base_and_arch() {
    let user = hive("user.reg");
    assert_eq!(user.base().as_deref(), Some("User\\S-1-5-21-0-0-0-1000"));
    assert_eq!(user.arch(), Some(Arch::Win64));
    assert_eq!(hive("system.reg").base().as_deref(), Some("Machine"));
}

#[test]
fn reads_typed_values() {
    let user = hive("user.reg");
    let cases = [
        ("Control Panel\\Desktop", "LogPixels", Value::Dword(96)),
        (
            "Control Panel\\Desktop",
            "Pattern",
            Value::ExpandString("%SystemRoot%\\pattern".into()),
        ),
        (
            "Control Panel\\Desktop",
            "UserPreferencesMask",
            Value::Binary(vec![0x9e, 0x1e, 0x07, 0x80, 0x12, 0, 0, 0]),
        ),
        (
            "Software\\Rikka\\Binary",
            "Blob",
            Value::Binary((0..40).collect()),
        ),
        (
            "Software\\Rikka\\Binary",
            "OddDword",
            Value::Other {
                kind: ValueType::DWORD,
                data: vec![1, 2],
            },
        ),
        (
            "Software\\Rikka\\Binary",
            "Unterminated",
            Value::Other {
                kind: ValueType::SZ,
                data: vec![0x41, 0],
            },
        ),
        (
            "Software\\Rikka\\Brackets[x]",
            "Name",
            Value::String("value [x]".into()),
        ),
        (
            "Software\\Rikka\\Strings",
            "",
            Value::String("default".into()),
        ),
        (
            "Software\\Rikka\\Strings",
            "Control",
            Value::String("\u{1}x\u{1}2".into()),
        ),
        (
            "Software\\Rikka\\Strings",
            "Escapes",
            Value::String("tab\there \"quoted\" back\\slash\nnew".into()),
        ),
        (
            "Software\\Rikka\\Strings",
            "Hexy",
            Value::String("éa".into()),
        ),
        (
            "Software\\Rikka\\Strings",
            "Multi",
            Value::MultiString(vec!["one".into(), "two".into()]),
        ),
        ("Software\\Rikka\\Strings", "Qword", Value::Qword(0x1000)),
        (
            "Software\\Rikka\\Strings",
            "Unicode",
            Value::String("café 日本".into()),
        ),
        (
            "software\\WINE\\dlloverrides",
            "D3D11",
            Value::String("native".into()),
        ),
    ];
    for (key, name, expected) in cases {
        assert_eq!(user.value(key, name), Some(expected), "{key} {name}");
    }
    let quirks = hive("quirks.reg");
    assert_eq!(
        quirks.value("Software\\Old", "Indented"),
        Some(Value::Dword(1))
    );
    assert_eq!(
        quirks.value("Software\\Quirky", "Hex"),
        Some(Value::Binary(vec![1, 2, 3, 4]))
    );
    assert_eq!(
        quirks.value("Software\\Quirky", "Raw"),
        Some(Value::String("café".into()))
    );
}

#[test]
fn writer_matches_wine_output() {
    let original = hive("user.reg");
    let mut rebuilt = Hive::parse(EMPTY_USER_HIVE).expect("parses");
    rebuilt.set_edit_time(edit_time());
    let mut pending = vec![String::new()];
    while let Some(key) = pending.pop() {
        for value in original.values(&key) {
            rebuilt.set_value(&key, &value.name, value.value);
        }
        for child in original.subkeys(&key).into_iter().rev() {
            pending.push(if key.is_empty() {
                child
            } else {
                format!("{key}\\{child}")
            });
        }
    }
    assert_eq!(
        String::from_utf8(rebuilt.to_bytes()).expect("utf-8"),
        String::from_utf8(fixture("user.reg")).expect("utf-8")
    );
}

#[test]
fn edits_change_only_their_keys() {
    let mut user = hive("user.reg");
    user.set_edit_time(jiff::Timestamp::from_second(1_800_000_000).expect("valid time"));
    user.set_value("Control Panel\\Desktop", "LogPixels", 144_u32);
    user.set_value("control panel\\desktop", "Wallpaper", "");
    assert!(user.delete_value("Software\\Rikka\\Strings", "hexy"));
    user.set_value(
        "Software\\Rikka\\New",
        "Created",
        Value::MultiString(vec!["a".into()]),
    );
    assert!(
        user.delete_key("Software\\Rikka\\Binary")
            .expect("not root")
    );
    assert!(user.is_modified());
    assert_eq!(
        String::from_utf8(user.to_bytes()).expect("utf-8"),
        String::from_utf8(fixture("user_edited.reg")).expect("utf-8")
    );
}

#[test]
fn edit_keeps_quirky_neighbours_byte_identical() {
    let original = fixture("quirks.reg");
    let mut quirks = Hive::parse(&original).expect("parses");
    quirks.set_edit_time(edit_time());
    quirks.set_value("Software\\Quirky", "Target", "after");
    quirks.set_value("Software\\Tail", "Next", 3_u32);
    let edited = String::from_utf8(quirks.to_bytes()).expect("utf-8");
    let original = String::from_utf8(original).expect("utf-8");
    let untouched = original
        .split_once("[Software\\\\Quirky]")
        .expect("quirky key")
        .0;
    assert!(edited.starts_with(untouched));
    assert!(edited.contains("#class=\"Rikka\"\n\"Hex\"=hex:01, 02 ,03,\\\n    04\n\"Raw\"=\"caf\u{e9}\"\n\"Target\"=\"after\"\n"));
    assert!(edited.ends_with("\"Last\"=dword:00000002\n\"Next\"=dword:00000003\n"));
}

#[test]
fn identical_value_leaves_hive_unmodified() {
    let bytes = fixture("user.reg");
    let mut user = Hive::parse(&bytes).expect("parses");
    user.set_value("Control Panel\\Desktop", "LogPixels", 96_u32);
    assert!(!user.is_modified());
    assert_eq!(user.to_bytes(), bytes);
}

#[test]
fn keys_exist_implicitly_and_compare_case_insensitively() {
    let mut user = hive("user.reg");
    assert!(user.contains_key("SOFTWARE\\rikka"));
    assert!(!user.contains_key("Software\\Missing"));
    assert_eq!(
        user.subkeys("software\\rikka"),
        ["Binary", "Brackets[x]", "Strings"]
    );
    assert!(!user.create_key("software\\RIKKA\\strings"));
    assert!(user.create_key("Software\\Rikka\\Empty"));
    assert!(user.contains_key("software\\rikka\\empty"));
}

#[test]
fn deleting_last_child_keeps_parent() {
    let mut user = hive("user.reg");
    assert!(
        user.delete_key("Software\\Wine\\DllOverrides")
            .expect("not root")
    );
    assert!(user.contains_key("Software\\Wine"));
    assert!(!user.contains_key("Software\\Wine\\DllOverrides"));
    let text = String::from_utf8(user.to_bytes()).expect("utf-8");
    assert!(text.contains("\n[Software\\\\Wine] "));
    assert!(matches!(user.delete_key(""), Err(Error::RootDeletion(_))));
}

#[test]
fn rejects_malformed_hives() {
    let cases: [(&[u8], Option<usize>); 4] = [
        (b"REGEDIT4\n", None),
        (b"WINE REGISTRY Version 2\n\"orphan\"=dword:1\n", Some(2)),
        (b"WINE REGISTRY Version 2\n[Key 1\n", Some(2)),
        (
            b"WINE REGISTRY Version 2\n[Key] 1\n\"v\"=hex:1ff\n",
            Some(3),
        ),
    ];
    for (bytes, line) in cases {
        match (Hive::parse(bytes), line) {
            (Err(Error::NotHive), None) => {}
            (Err(Error::Malformed { line: found, .. }), Some(line)) => assert_eq!(found, line),
            (other, _) => panic!("unexpected result {other:?}"),
        }
    }
}
