mod any_hives;

use std::time::{Duration, UNIX_EPOCH};

use wine_registry::{Data, Error, Hive};

const UNINSTALL: &str = "Software\\Microsoft\\Windows\\CurrentVersion\\Uninstall";

fn sample() -> String {
    std::fs::read_to_string("tests/data/user.reg").expect("the sample hive is readable")
}

#[test]
fn unchanged_hive_renders_byte_for_byte() {
    let text = sample();
    assert_eq!(Hive::parse(&text).unwrap().to_string(), text);
}

#[test]
fn reads_typed_values() {
    let hive = Hive::parse(&sample()).unwrap();
    let game = format!("{UNINSTALL}\\Game");
    let tool = format!("{UNINSTALL}\\TOOL");
    assert_eq!(
        hive.value("control panel\\desktop", Some("logpixels")),
        Some(&Data::Dword(0x60))
    );
    assert_eq!(
        hive.value(game.as_str(), Some("DisplayName")),
        Some(&Data::String("ゲーム Deluxe é1".to_owned()))
    );
    assert_eq!(
        hive.value(game.as_str(), Some("UninstallString")),
        Some(&Data::String(
            "C:\\Games\\unins000.exe \"quoted\"\t\u{1}7\u{1}x".to_owned()
        ))
    );
    assert_eq!(
        hive.value(tool.as_str(), None),
        Some(&Data::String("default".to_owned()))
    );
    assert_eq!(
        hive.value(tool.as_str(), Some("Paths")),
        Some(&Data::MultiString(vec![
            "C:\\one".to_owned(),
            "D:\\two".to_owned()
        ]))
    );
    assert_eq!(
        hive.value(tool.as_str(), Some("Home")),
        Some(&Data::ExpandString("%USERPROFILE%\\tool".to_owned()))
    );
    assert_eq!(
        hive.value(tool.as_str(), Some("Blob")),
        Some(&Data::Binary {
            kind: 3,
            bytes: (0..=0x19).collect()
        })
    );
    assert_eq!(
        hive.value(tool.as_str(), Some("Typed")),
        Some(&Data::Binary {
            kind: 0xb,
            bytes: vec![1, 0, 0, 0, 0, 0, 0, 0]
        })
    );
}

#[test]
fn rewriting_every_value_reproduces_wine_output() {
    let text = sample();
    let mut hive = Hive::parse(&text).unwrap();
    let game = format!("{UNINSTALL}\\Game");
    let tool = format!("{UNINSTALL}\\Tool");
    let values = [
        ("Control Panel\\Desktop", Some("LogPixels")),
        ("Control Panel\\Desktop", Some("Wallpaper")),
        (game.as_str(), Some("DisplayName")),
        (game.as_str(), Some("UninstallString")),
        (tool.as_str(), None),
        (tool.as_str(), Some("Paths")),
        (tool.as_str(), Some("Home")),
        (tool.as_str(), Some("Blob")),
        (tool.as_str(), Some("Typed")),
        ("Software\\Wine\\DllOverrides", Some("d3dcompiler_47")),
    ];
    for (path, name) in values {
        let data = hive.value(path, name).unwrap().clone();
        hive.set(path, name, data, UNIX_EPOCH).unwrap();
    }
    assert_eq!(hive.to_string(), text);
}

#[test]
fn edits_touch_only_their_lines() {
    let text = sample();
    let mut hive = Hive::parse(&text).unwrap();
    let now = UNIX_EPOCH + Duration::from_secs(1_765_900_000);
    hive.set(
        "Software\\Wine",
        Some("Version"),
        Data::String("win11".to_owned()),
        now,
    )
    .unwrap();
    hive.set(
        "Software\\Wine\\DllOverrides",
        Some("d3dcompiler_47"),
        Data::String("builtin".to_owned()),
        now,
    )
    .unwrap();
    assert!(hive.remove("Control Panel\\Desktop", Some("Wallpaper")));
    assert!(!hive.remove("Control Panel\\Desktop", Some("Wallpaper")));

    let written = hive.to_string();
    let expected = text
        .replace("\"Wallpaper\"=\"\"\n", "")
        .replace("\"native,builtin\"", "\"builtin\"")
        + "\n[Software\\\\Wine] 1765900000\n#time=1dc6ea32b553000\n\"Version\"=\"win11\"\n";
    assert_eq!(written, expected);

    let reread = Hive::parse(&written).unwrap();
    assert_eq!(
        reread.value("software\\wine", Some("version")),
        Some(&Data::String("win11".to_owned()))
    );
}

#[test]
fn rejects_foreign_files() {
    assert!(matches!(Hive::parse("REGEDIT4\n"), Err(Error::Foreign)));
    assert!(matches!(
        Hive::parse("WINE REGISTRY Version 2\n\"orphan\"=\"x\"\n"),
        Err(Error::Orphan(2))
    ));
}
