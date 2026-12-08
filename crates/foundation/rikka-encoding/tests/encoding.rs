use rikka_encoding::{
    SHIFT_JIS, UTF_8, UTF_16BE, UTF_16LE, Unencodable, WINDOWS_1252, decode, encode,
};

#[test]
fn every_writable_form_decodes_back() {
    let text = "吾輩は猫である。名前はまだ無い。\n";
    for (encoding, bom) in [
        (UTF_8, false),
        (UTF_8, true),
        (UTF_16LE, true),
        (UTF_16BE, true),
        (SHIFT_JIS, false),
    ] {
        let bytes = encode(text, encoding, bom).expect("an encodable text");
        let decoded = decode(bytes);
        assert_eq!(
            (decoded.text.as_str(), decoded.encoding, decoded.bom),
            (text, encoding, bom),
            "{} with mark {bom}",
            encoding.name()
        );
    }
}

#[test]
fn byte_order_marks_lead_unicode_forms_only() {
    assert_eq!(&*encode("a", UTF_8, true).unwrap(), b"\xEF\xBB\xBFa");
    assert_eq!(&*encode("a", UTF_16LE, true).unwrap(), b"\xFF\xFEa\0");
    assert_eq!(&*encode("a", UTF_16BE, false).unwrap(), b"\0a");
    assert_eq!(&*encode("a", SHIFT_JIS, true).unwrap(), b"a");
}

#[test]
fn unmappable_character_is_refused() {
    assert_eq!(
        encode("café ☕", WINDOWS_1252, false),
        Err(Unencodable::Character {
            encoding: WINDOWS_1252,
            character: '☕',
        })
    );
}
