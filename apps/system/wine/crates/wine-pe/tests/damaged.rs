use rikka_test_property::Property;
use wine_pe::{Error, Executable, IconChoice};

use crate::support;

#[test]
fn damaged_executables_never_panic() {
    let whole = support::executable();
    Property::new()
        .cases(4096)
        .check(|source| source.damage(&whole), |bytes| read(&bytes.0));
}

fn read(bytes: &[u8]) {
    if let Ok(executable) = Executable::parse(bytes) {
        let _ = executable.icon(IconChoice::Index(0));
        let _ = executable.version_strings();
    }
}

#[test]
fn an_icon_repeated_without_end_is_refused() {
    let bytes = support::executable_repeating_an_icon(u16::MAX, 1 << 20);
    let executable = Executable::parse(&bytes).unwrap();
    assert!(matches!(
        executable.icon(IconChoice::Index(0)),
        Err(Error::TooLarge(_))
    ));
}
