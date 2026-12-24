mod damaged;
mod support;

use wine_pe::{Error, Executable, IconChoice, VersionStrings};

#[test]
fn reassembles_group_icon_as_icon_file() {
    let bytes = support::executable();
    let executable = Executable::parse(&bytes).unwrap();
    let expected = support::expected_icon_file();
    assert_eq!(
        executable.icon(IconChoice::Index(0)).unwrap(),
        Some(expected.clone())
    );
    assert_eq!(
        executable
            .icon(IconChoice::from_location(-i32::from(support::GROUP_ID)))
            .unwrap(),
        Some(expected)
    );
    assert_eq!(executable.icon(IconChoice::Index(1)).unwrap(), None);
}

#[test]
fn prefers_english_version_strings() {
    let bytes = support::executable();
    let strings = Executable::parse(&bytes)
        .unwrap()
        .version_strings()
        .unwrap();
    assert_eq!(
        strings,
        Some(VersionStrings {
            product_name: Some("Rikka Test Game".to_owned()),
            file_description: Some("Test launcher".to_owned()),
            company_name: Some("Rikka".to_owned()),
            product_version: None,
        })
    );
}

#[test]
fn rejects_other_files_and_survives_truncation() {
    assert_eq!(
        Executable::parse(b"\x7fELF").unwrap_err(),
        Error::NotExecutable
    );
    assert_eq!(Executable::parse(b"MZ").unwrap_err(), Error::Truncated);
    let bytes = support::executable();
    for length in 0..bytes.len() {
        if let Ok(executable) = Executable::parse(&bytes[..length]) {
            let _ = executable.icon(IconChoice::Index(0));
            let _ = executable.version_strings();
        }
    }
}
