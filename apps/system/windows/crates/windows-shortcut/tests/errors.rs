use windows_shortcut::{Error, Shortcut};

use crate::support::*;

fn full_featured() -> Vec<u8> {
    let items = [
        root_item(MY_COMPUTER),
        drive_item("C:\\"),
        folder_item("Games"),
        file_item_with_long_name("RUN~1.EXE", "run game.exe"),
    ];
    let info = local_link_info(&LinkInfoStrings {
        base_ansi: Some(b"C:\\Games"),
        base_wide: Some("C:\\Games"),
        suffix_ansi: b"run.exe",
        suffix_wide: Some("run.exe"),
    });
    let strings: Vec<Vec<u8>> = [
        "desc",
        "..\\run.exe",
        "C:\\Games",
        "-a",
        "%SystemRoot%\\i.ico",
    ]
    .iter()
    .map(|text| string_entry(text, true))
    .collect();
    let flags = HAS_ID_LIST
        | HAS_LINK_INFO
        | HAS_NAME
        | HAS_RELATIVE_PATH
        | HAS_WORKING_DIR
        | HAS_ARGUMENTS
        | HAS_ICON_LOCATION
        | IS_UNICODE;
    let mut sections = vec![id_list(&items), info];
    sections.extend(strings);
    let first = root_item(PROGRAM_FILES);
    let extra = [
        environment_block(
            0xa000_0001,
            "%ProgramFiles%\\g.exe",
            "%ProgramFiles%\\g.exe",
        ),
        environment_block(0xa000_0007, "", "%SystemRoot%\\i.ico"),
        known_folder_block(PROGRAM_FILES, first.len() as u32),
    ];
    assemble(header(flags, 1, 1), &sections, &extra)
}

fn replace(data: &[u8], at: usize, bytes: &[u8]) -> Vec<u8> {
    let mut data = data.to_vec();
    data[at..at + bytes.len()].copy_from_slice(bytes);
    data
}

#[test]
fn damaged_files_are_refused() {
    let id_list_flag = header(HAS_ID_LIST, 0, 1);
    let info_flag = header(HAS_LINK_INFO, 0, 1);
    let name_flag = header(HAS_NAME, 0, 1);
    let valid_header = header(0, 0, 1);
    let cases: Vec<(&str, Vec<u8>, Error)> = vec![
        ("empty", Vec::new(), Error::NotShortcut),
        (
            "text",
            b"[InternetShortcut]\r\nURL=https://example.com\r\n".to_vec(),
            Error::NotShortcut,
        ),
        (
            "wrong class id",
            replace(&valid_header, 4, &[0xff]),
            Error::NotShortcut,
        ),
        (
            "wrong header size",
            replace(&valid_header, 0, &[0x4d]),
            Error::NotShortcut,
        ),
        (
            "short header",
            valid_header[..0x20].to_vec(),
            Error::Truncated { what: "header" },
        ),
        (
            "missing id list",
            id_list_flag.clone(),
            Error::Truncated {
                what: "link target id list",
            },
        ),
        (
            "id list longer than file",
            [id_list_flag.clone(), vec![0xff, 0x00, 1, 2]].concat(),
            Error::Truncated {
                what: "link target id list",
            },
        ),
        (
            "id list item of one byte",
            [id_list_flag.clone(), vec![4, 0, 1, 0, 0, 0]].concat(),
            Error::Damaged {
                what: "link target id list",
            },
        ),
        (
            "id list item beyond list",
            [id_list_flag.clone(), vec![4, 0, 9, 0, 0, 0]].concat(),
            Error::Damaged {
                what: "link target id list",
            },
        ),
        (
            "missing link info",
            info_flag.clone(),
            Error::Truncated { what: "link info" },
        ),
        (
            "link info longer than file",
            [info_flag.clone(), 0x100u32.to_le_bytes().to_vec()].concat(),
            Error::Truncated { what: "link info" },
        ),
        (
            "link info header too small",
            [
                info_flag.clone(),
                [0x1cu32.to_le_bytes(), 4u32.to_le_bytes()].concat(),
                vec![0; 20],
            ]
            .concat(),
            Error::Damaged { what: "link info" },
        ),
        (
            "link info string out of range",
            [info_flag.clone(), {
                let mut info = local_link_info(&LinkInfoStrings {
                    base_ansi: Some(b"C:\\a"),
                    base_wide: None,
                    suffix_ansi: b"",
                    suffix_wide: None,
                });
                info[16..20].copy_from_slice(&0x1000u32.to_le_bytes());
                info
            }]
            .concat(),
            Error::Damaged { what: "link info" },
        ),
        (
            "missing string",
            name_flag.clone(),
            Error::Truncated {
                what: "string data",
            },
        ),
        (
            "string past end",
            [name_flag.clone(), vec![200, 0, b'a']].concat(),
            Error::Truncated {
                what: "string data",
            },
        ),
        (
            "extra block of five bytes",
            [valid_header.clone(), vec![5, 0, 0, 0, 1]].concat(),
            Error::Damaged { what: "extra data" },
        ),
        (
            "extra block past end",
            [valid_header.clone(), vec![0x10, 0, 0, 0, 1, 0, 0, 0xa0]].concat(),
            Error::Truncated { what: "extra data" },
        ),
    ];
    for (name, data, expected) in cases {
        assert_eq!(
            Shortcut::parse(&data, &environment(&[])).err(),
            Some(expected),
            "{name}"
        );
    }
}

#[test]
fn full_featured_file_parses() {
    let shortcut = Shortcut::parse(
        &full_featured(),
        &environment(&[("ProgramFiles", "C:\\PF")]),
    )
    .unwrap();
    assert_eq!(shortcut.target.as_deref(), Some("C:\\PF\\g.exe"));
    assert_eq!(shortcut.description.as_deref(), Some("desc"));
}

#[test]
fn every_prefix_is_survived() {
    let data = full_featured();
    let environment = environment(&[("ProgramFiles", "C:\\PF")]);
    for length in 0..data.len() {
        let _ = Shortcut::parse(&data[..length], &environment);
    }
}

#[test]
fn every_flipped_byte_is_survived() {
    let data = full_featured();
    let environment = environment(&[("ProgramFiles", "C:\\PF"), ("SystemRoot", "C:\\W")]);
    for position in 0..data.len() {
        for value in [0x00, 0xff, 0x01, 0x80] {
            let mut damaged = data.clone();
            damaged[position] = value;
            let _ = Shortcut::parse(&damaged, &environment);
        }
    }
}
