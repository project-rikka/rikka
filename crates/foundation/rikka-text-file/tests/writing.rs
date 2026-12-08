use std::fs;

use rikka_encoding::{SHIFT_JIS, UTF_8, UTF_16LE, Unencodable};
use rikka_text_file::{Error, Format, TextFile};

use crate::scratch;

#[test]
fn save_keeps_source_encoding() {
    let path = scratch("shift-jis");
    let prose = "吾輩は猫である。名前はまだ無い。\n\
                 どこで生れたかとんと見当がつかぬ。\n";
    let shift_jis = Format::new(SHIFT_JIS, false);
    fs::write(&path, shift_jis.encode(prose).unwrap()).unwrap();

    let read = TextFile::read(&path).expect("a readable file");
    assert_eq!(read.text, prose);
    assert_eq!(read.format, shift_jis);
    assert!(!read.truncated);

    let edited = format!("{prose}名前はもうある。\n");
    TextFile::write(&path, &edited, read.format).expect("a write");
    assert_eq!(
        fs::read(&path).unwrap(),
        &*shift_jis.encode(&edited).unwrap()
    );
}

#[test]
fn save_keeps_byte_order_marks() {
    for (name, encoding, original, edited) in [
        (
            "utf-8",
            UTF_8,
            b"\xEF\xBB\xBFline\n".as_slice(),
            b"\xEF\xBB\xBFedited\n".as_slice(),
        ),
        (
            "utf-16",
            UTF_16LE,
            b"\xFF\xFEl\0i\0n\0e\0\n\0".as_slice(),
            b"\xFF\xFEe\0d\0i\0t\0e\0d\0\n\0".as_slice(),
        ),
    ] {
        let path = scratch(name);
        fs::write(&path, original).unwrap();

        let read = TextFile::read(&path).expect("a readable file");
        assert_eq!(read.text, "line\n", "{name}");
        assert_eq!(read.format, Format::new(encoding, true), "{name}");

        TextFile::write(&path, "edited\n", read.format).expect("a write");
        assert_eq!(fs::read(&path).unwrap(), edited, "{name}");
    }
}

#[test]
fn unencodable_save_leaves_file_untouched() {
    let path = scratch("unencodable");
    fs::write(&path, b"plain\n").unwrap();

    let refused = TextFile::write(&path, "絵文字 🍣\n", Format::new(SHIFT_JIS, false));
    assert!(matches!(
        refused,
        Err(Error::Unencodable(Unencodable::Character {
            encoding,
            character: '🍣',
        })) if encoding == SHIFT_JIS
    ));
    assert_eq!(fs::read(&path).unwrap(), b"plain\n");

    TextFile::write(&path, "絵文字 🍣\n", Format::new(UTF_8, false)).expect("a write");
    assert_eq!(fs::read_to_string(&path).unwrap(), "絵文字 🍣\n");
}
