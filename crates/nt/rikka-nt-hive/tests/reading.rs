use rikka_nt_hive::{Error, Hive};

use crate::support::{Builder, NewValue};

fn hive(big: &[u8]) -> Vec<u8> {
    let mut builder = Builder::new();
    let select = builder.key(
        "Select",
        None,
        &[
            NewValue {
                name: "Current",
                kind: 4,
                data: &[1, 0, 0, 0],
            },
            NewValue {
                name: "Text",
                kind: 1,
                data: b"a\0b\0\0\0",
            },
            NewValue {
                name: "Big",
                kind: 3,
                data: big,
            },
        ],
    );
    let japanese = builder.key("設定", None, &[]);
    let first = builder.list(b"li", &[select]);
    let second = builder.list(b"li", &[japanese]);
    let index = builder.list(b"ri", &[first, second]);
    let root = builder.key("ROOT", Some((2, index)), &[]);
    builder.finish(root)
}

#[test]
fn keys_and_values_are_read() {
    let big: Vec<u8> = (0..40_000u32).map(|index| index as u8).collect();
    let hive = Hive::new(hive(&big)).unwrap();
    let root = hive.root().unwrap();
    let names: Vec<_> = root
        .subkeys()
        .unwrap()
        .iter()
        .map(|key| key.name().unwrap())
        .collect();
    assert_eq!(names, ["Select", "設定"]);

    let select = root.subkey("sELECT").unwrap().unwrap();
    assert_eq!(hive.key(select.offset()).unwrap().name().unwrap(), "Select");
    let values = select.values().unwrap();
    assert_eq!(values[0].name, "Current");
    assert_eq!((values[0].kind, &*values[0].data), (4, &[1, 0, 0, 0][..]));
    assert_eq!(&*values[1].data, b"a\0b\0\0\0");
    assert_eq!(&*values[2].data, big);
    assert!(root.subkey("Missing").unwrap().is_none());
}

#[test]
fn keys_tell_who_may_use_them() {
    const DESCRIPTOR: [u8; 20] = [
        1, 0, 4, 0x80, 20, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
    ];
    let mut builder = Builder::new();
    let root = builder.key("ROOT", None, &[]);
    builder.secure(root, &DESCRIPTOR);
    let hive = Hive::new(builder.finish(root)).unwrap();
    let security = hive.root().unwrap().security().unwrap();
    assert_eq!(security, Some(&DESCRIPTOR[..]));
}

#[test]
fn damaged_hives_are_refused() {
    assert_eq!(Hive::new(b"text").unwrap_err(), Error::Signature);
    let whole = hive(&[0; 20_000]);
    for len in (0x1000..whole.len()).step_by(64) {
        if let Ok(hive) = Hive::new(&whole[..len])
            && let Ok(root) = hive.root()
        {
            for key in root.subkeys().unwrap_or_default() {
                let _ = key.values();
            }
        }
    }
}
