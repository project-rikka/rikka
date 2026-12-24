use rikka_test_property::Property;
use wine_shell_link::{Error, IconLocation, ShellLink};

const CLSID: [u8; 16] = [
    0x01, 0x14, 0x02, 0x00, 0x00, 0x00, 0x00, 0x00, 0xc0, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x46,
];

fn header(flags: u32, icon_index: i32) -> Vec<u8> {
    let mut out = vec![0; 0x4c];
    out[0..4].copy_from_slice(&0x4c_u32.to_le_bytes());
    out[4..20].copy_from_slice(&CLSID);
    out[0x14..0x18].copy_from_slice(&flags.to_le_bytes());
    out[0x38..0x3c].copy_from_slice(&icon_index.to_le_bytes());
    out
}

fn utf16z(text: &str) -> Vec<u8> {
    text.encode_utf16()
        .chain(std::iter::once(0))
        .flat_map(u16::to_le_bytes)
        .collect()
}

fn unicode_string(text: &str) -> Vec<u8> {
    let units: Vec<u16> = text.encode_utf16().collect();
    let mut out = u16::try_from(units.len()).unwrap().to_le_bytes().to_vec();
    out.extend(units.into_iter().flat_map(u16::to_le_bytes));
    out
}

fn link_info(ansi: &str, unicode: &str) -> Vec<u8> {
    let header = 0x24_u32;
    let ansi_at = header;
    let ansi_bytes: Vec<u8> = ansi.bytes().chain(std::iter::once(0)).collect();
    let suffix_at = ansi_at + u32::try_from(ansi_bytes.len()).unwrap();
    let unicode_at = suffix_at + 1;
    let unicode_bytes = utf16z(unicode);
    let unicode_suffix_at = unicode_at + u32::try_from(unicode_bytes.len()).unwrap();
    let size = unicode_suffix_at + 2;
    let mut out = Vec::new();
    for value in [
        size,
        header,
        1,
        0,
        ansi_at,
        0,
        suffix_at,
        unicode_at,
        unicode_suffix_at,
    ] {
        out.extend_from_slice(&value.to_le_bytes());
    }
    out.extend_from_slice(&ansi_bytes);
    out.push(0);
    out.extend_from_slice(&unicode_bytes);
    out.extend_from_slice(&[0, 0]);
    out
}

fn environment_block(signature: u32, target: &str) -> Vec<u8> {
    let mut out = vec![0; 0x314];
    out[0..4].copy_from_slice(&0x314_u32.to_le_bytes());
    out[4..8].copy_from_slice(&signature.to_le_bytes());
    let unicode = utf16z(target);
    out[8 + 260..8 + 260 + unicode.len()].copy_from_slice(&unicode);
    out
}

#[test]
fn reads_unicode_link_with_link_info() {
    let mut bytes = header(0x2 | 0x4 | 0x10 | 0x20 | 0x40 | 0x80, -101);
    bytes.extend(link_info("C:\\Games\\Game.exe", "C:\\Games\\ゲーム.exe"));
    for text in [
        "Play the game",
        "C:\\Games",
        "-windowed \"quoted\"",
        "C:\\Games\\icon.ico",
    ] {
        bytes.extend(unicode_string(text));
    }
    bytes.extend_from_slice(&0_u32.to_le_bytes());

    assert_eq!(
        ShellLink::parse(&bytes).unwrap(),
        ShellLink {
            target: Some("C:\\Games\\ゲーム.exe".to_owned()),
            relative_path: None,
            working_dir: Some("C:\\Games".to_owned()),
            arguments: Some("-windowed \"quoted\"".to_owned()),
            description: Some("Play the game".to_owned()),
            icon: Some(IconLocation {
                path: "C:\\Games\\icon.ico".to_owned(),
                index: -101,
            }),
        }
    );
}

#[test]
fn damaged_links_never_panic() {
    let mut original = header(0x2 | 0x4 | 0x10 | 0x20 | 0x40 | 0x80, -101);
    original.extend(link_info("C:\\Games\\Game.exe", "C:\\Games\\Game.exe"));
    for text in ["Play", "C:\\Games", "-windowed", "C:\\Games\\icon.ico"] {
        original.extend(unicode_string(text));
    }
    original.extend(environment_block(0xa000_0001, "%WINDIR%\\Game.exe"));
    original.extend_from_slice(&0_u32.to_le_bytes());
    Property::new().cases(2048).check(
        |source| source.damage(&original),
        |damaged| {
            let _ = ShellLink::parse(&damaged.0);
        },
    );
}

#[test]
fn ends_counted_strings_at_their_terminator() {
    let mut bytes = header(0x2 | 0x10 | 0x20 | 0x80, 0);
    bytes.extend(link_info("C:\\Game\\game.exe", "C:\\Game\\game.exe"));
    bytes.extend(unicode_string("C:\\Game\0"));
    bytes.extend(unicode_string("\0"));
    bytes.extend_from_slice(&0_u32.to_le_bytes());

    let link = ShellLink::parse(&bytes).unwrap();
    assert_eq!(link.working_dir.as_deref(), Some("C:\\Game"));
    assert_eq!(link.arguments, None);
}

#[test]
fn falls_back_to_item_ids_and_environment_block() {
    let mut items = Vec::new();
    let mut item = |payload: Vec<u8>| {
        items.extend_from_slice(&u16::try_from(payload.len() + 2).unwrap().to_le_bytes());
        items.extend(payload);
    };
    item([vec![0x1f, 0x50], vec![0; 16]].concat());
    item([vec![0x2f], b"C:\\\0".to_vec(), vec![0; 4]].concat());
    for name in ["Program Files", "Tool.exe"] {
        item(
            [
                vec![0x31],
                vec![0; 11],
                name.as_bytes().to_vec(),
                vec![0, 0],
            ]
            .concat(),
        );
    }
    items.extend_from_slice(&[0, 0]);
    let mut from_items = header(0x1, 0);
    from_items.extend_from_slice(&u16::try_from(items.len()).unwrap().to_le_bytes());
    from_items.extend(items);
    from_items.extend_from_slice(&0_u32.to_le_bytes());
    assert_eq!(
        ShellLink::parse(&from_items).unwrap().target.as_deref(),
        Some("C:\\Program Files\\Tool.exe")
    );

    let mut from_environment = header(0x80, 3);
    from_environment.extend(environment_block(
        0xa000_0001,
        "%ProgramFiles%\\App\\app.exe",
    ));
    from_environment.extend(environment_block(
        0xa000_0007,
        "%ProgramFiles%\\App\\app.ico",
    ));
    from_environment.extend_from_slice(&0_u32.to_le_bytes());
    let link = ShellLink::parse(&from_environment).unwrap();
    assert_eq!(link.target.as_deref(), Some("%ProgramFiles%\\App\\app.exe"));
    assert_eq!(
        link.icon,
        Some(IconLocation {
            path: "%ProgramFiles%\\App\\app.ico".to_owned(),
            index: 3
        })
    );
}

#[test]
fn rejects_foreign_data_and_survives_truncation() {
    assert_eq!(ShellLink::parse(b"[InternetShortcut]"), Err(Error::Foreign));
    let mut bytes = header(0x2 | 0x20 | 0x80, 0);
    bytes.extend(link_info("C:\\a.exe", "C:\\a.exe"));
    bytes.extend(unicode_string("--flag"));
    for length in 0..bytes.len() {
        let _ = ShellLink::parse(&bytes[..length]);
    }
}
