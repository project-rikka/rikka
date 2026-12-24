use std::time::UNIX_EPOCH;

use rikka_test_property::{Property, Source};
use wine_registry::{Data, Hive};

use crate::sample;

const KEY: &str = "Software\\Rikka";

#[test]
fn a_damaged_hive_that_opens_keeps_opening() {
    let whole = sample();
    Property::new().cases(2048).check(
        |source| source.damage(whole.as_bytes()),
        |bytes| {
            let text = String::from_utf8_lossy(&bytes.0).into_owned();
            if let Ok(hive) = Hive::parse(&text) {
                let written = hive.to_string();
                assert_eq!(newlines(&written), newlines(&text));
                assert_eq!(Hive::parse(&written).unwrap().to_string(), written);
            }
        },
    );
}

fn newlines(text: &str) -> usize {
    text.matches('\n').count()
}

fn text(source: &mut Source) -> String {
    source.string(0..=12).replace('\0', "")
}

fn data(source: &mut Source) -> Data {
    match source.below(5) {
        0 => Data::String(text(source)),
        1 => Data::ExpandString(text(source)),
        2 => Data::MultiString(source.vec(0..=4, |source| format!("{}.", text(source)))),
        3 => Data::Dword(source.int(0..=u32::MAX)),
        _ => Data::Binary {
            kind: source.pick(&[0, 3, 11]),
            bytes: source.bytes(0..=200),
        },
    }
}

#[test]
fn written_values_come_back() {
    let whole = sample();
    Property::new().cases(1024).check(
        |source| {
            source.vec(1..=6, |source| {
                let name = source.bool().then(|| text(source));
                (name, data(source))
            })
        },
        |values| {
            let mut hive = Hive::parse(&whole).unwrap();
            for (name, data) in values {
                hive.set(KEY, name.as_deref(), data.clone(), UNIX_EPOCH)
                    .unwrap();
                hive = Hive::parse(&hive.to_string()).unwrap();
                assert_eq!(hive.value(KEY, name.as_deref()), Some(&data), "{name:?}");
            }
        },
    );
}
