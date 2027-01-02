use rikka_nt_executive::security::{Mistake, write_descriptor, write_sid};

type Write = fn(&[u16], &mut [u8]) -> Result<usize, Mistake>;

fn written(write: Write, text: &str) -> Result<Vec<u8>, Mistake> {
    let text: Vec<u16> = text.encode_utf16().collect();
    let mut bytes = vec![0xaa; write(&text, &mut [])?];
    assert_eq!(write(&text, &mut bytes), Ok(bytes.len()));
    Ok(bytes)
}

fn joined(parts: &[&[u8]]) -> Vec<u8> {
    parts.concat()
}

const SYSTEM: &[u8] = &[1, 1, 0, 0, 0, 0, 0, 5, 18, 0, 0, 0];
const ADMINISTRATORS: &[u8] = &[1, 2, 0, 0, 0, 0, 0, 5, 32, 0, 0, 0, 0x20, 2, 0, 0];
const WORLD: &[u8] = &[1, 1, 0, 0, 0, 0, 0, 1, 0, 0, 0, 0];
const MEDIUM: &[u8] = &[1, 1, 0, 0, 0, 0, 0, 16, 0, 0x20, 0, 0];

#[test]
fn an_identifier_is_told_by_letters_or_numbers() {
    for (text, expected) in [
        ("SY", SYSTEM),
        ("sy", SYSTEM),
        ("S-1-5-18", SYSTEM),
        ("S-1-0x5-0x12", SYSTEM),
        ("BA", ADMINISTRATORS),
        ("S-1-5-32-544", ADMINISTRATORS),
        ("ME", MEDIUM),
    ] {
        assert_eq!(written(write_sid, text).as_deref(), Ok(expected), "{text}");
    }
}

#[test]
fn a_wrong_identifier_is_refused() {
    let too_many = format!("S-1-5{}", "-1".repeat(16));
    for text in [
        "",
        "ZZ",
        "DA",
        "SYBA",
        "S-1-",
        "S-1-5-",
        "S-1-5-4294967296",
        "S-1-281474976710656-1",
        &too_many,
    ] {
        let refused = written(write_sid, text);
        assert_eq!(refused, Err(Mistake::Identifier), "{text}");
    }
}

#[test]
fn a_descriptor_of_a_device_is_one_block() {
    let text = "D:P(A;;GA;;;SY)(A;OICI;GRGWGX;;;BA)(D;;0x12019f;;;WD)";
    let expected = joined(&[
        &[
            1, 0, 4, 0x90, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 20, 0, 0, 0,
        ],
        &[2, 0, 72, 0, 3, 0, 0, 0],
        &[0, 0, 20, 0, 0, 0, 0, 0x10],
        SYSTEM,
        &[0, 3, 24, 0, 0, 0, 0, 0xe0],
        ADMINISTRATORS,
        &[1, 0, 20, 0, 0x9f, 1, 0x12, 0],
        WORLD,
    ]);
    assert_eq!(written(write_descriptor, text), Ok(expected));
}

#[test]
fn a_descriptor_has_owner_group_and_label() {
    let text = "O:S-1-5-18 G:BA D:(A;;FA;;;WD) S:AI(ML;;NW;;;ME)";
    let expected = joined(&[
        &[
            1, 0, 0x14, 0x88, 20, 0, 0, 0, 32, 0, 0, 0, 76, 0, 0, 0, 48, 0, 0, 0,
        ],
        SYSTEM,
        ADMINISTRATORS,
        &[2, 0, 28, 0, 1, 0, 0, 0],
        &[0, 0, 20, 0, 0xff, 1, 0x1f, 0],
        WORLD,
        &[2, 0, 28, 0, 1, 0, 0, 0],
        &[0x11, 0, 20, 0, 1, 0, 0, 0],
        MEDIUM,
    ]);
    assert_eq!(written(write_descriptor, text), Ok(expected));
}

#[test]
fn a_list_may_be_empty_or_absent() {
    let empty = written(write_descriptor, "D:").unwrap();
    assert_eq!(empty[2..4], [4, 0x80]);
    assert_eq!(empty[16..], [20, 0, 0, 0, 2, 0, 8, 0, 0, 0, 0, 0]);
    let absent = written(write_descriptor, "D:NO_ACCESS_CONTROL").unwrap();
    assert_eq!(absent[2..4], [4, 0x80]);
    assert_eq!(absent[16..], [0; 4]);
}

#[test]
fn a_wrong_descriptor_is_refused() {
    for (text, mistake) in [
        ("X:", Mistake::Part),
        ("D:D:", Mistake::Part),
        ("D:(A;;GA;;;SY", Mistake::List),
        ("D:(Q;;GA;;;SY)", Mistake::List),
        ("D:(A;;ZZ;;;SY)", Mistake::List),
        (
            "D:(A;;GA;00000000-0000-0000-0000-000000000000;;SY)",
            Mistake::List,
        ),
        ("D:(A;;GA;;;ZZ)", Mistake::Identifier),
        ("O:", Mistake::Identifier),
    ] {
        assert_eq!(written(write_descriptor, text), Err(mistake), "{text}");
    }
}
