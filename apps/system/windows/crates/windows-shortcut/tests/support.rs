use std::collections::HashMap;
use std::path::PathBuf;

pub(crate) const HAS_ID_LIST: u32 = 1 << 0;
pub(crate) const HAS_LINK_INFO: u32 = 1 << 1;
pub(crate) const HAS_NAME: u32 = 1 << 2;
pub(crate) const HAS_RELATIVE_PATH: u32 = 1 << 3;
pub(crate) const HAS_WORKING_DIR: u32 = 1 << 4;
pub(crate) const HAS_ARGUMENTS: u32 = 1 << 5;
pub(crate) const HAS_ICON_LOCATION: u32 = 1 << 6;
pub(crate) const IS_UNICODE: u32 = 1 << 7;

pub(crate) const MY_COMPUTER: &str = "20D04FE0-3AEA-1069-A2D8-08002B30309D";
pub(crate) const PROGRAM_FILES: &str = "905E63B6-C1BF-494E-B29C-65B732D3D21A";

pub(crate) fn fixture(name: &str) -> Vec<u8> {
    let path = PathBuf::from("apps/system/windows/crates/windows-shortcut/tests/data").join(name);
    std::fs::read(&path)
        .unwrap_or_else(|error| panic!("failed to read {}: {error}", path.display()))
}

pub(crate) fn environment(pairs: &[(&str, &str)]) -> HashMap<String, String> {
    pairs
        .iter()
        .map(|(name, value)| ((*name).to_owned(), (*value).to_owned()))
        .collect()
}

pub(crate) fn guid(text: &str) -> [u8; 16] {
    let digits: Vec<u8> = text
        .bytes()
        .filter(|byte| *byte != b'-')
        .map(|byte| (byte as char).to_digit(16).unwrap() as u8)
        .collect();
    let byte = |index: usize| digits[index * 2] << 4 | digits[index * 2 + 1];
    let mut out = [0u8; 16];
    for (target, source) in [3, 2, 1, 0, 5, 4, 7, 6, 8, 9, 10, 11, 12, 13, 14, 15]
        .into_iter()
        .enumerate()
    {
        out[target] = byte(source);
    }
    out
}

pub(crate) fn header(flags: u32, icon_index: i32, show_command: u32) -> Vec<u8> {
    let mut out = Vec::new();
    out.extend_from_slice(&0x4cu32.to_le_bytes());
    out.extend_from_slice(&[
        0x01, 0x14, 0x02, 0x00, 0x00, 0x00, 0x00, 0x00, 0xc0, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00,
        0x46,
    ]);
    out.extend_from_slice(&flags.to_le_bytes());
    out.extend_from_slice(&0x20u32.to_le_bytes());
    out.extend_from_slice(&[0; 24]);
    out.extend_from_slice(&0u32.to_le_bytes());
    out.extend_from_slice(&icon_index.to_le_bytes());
    out.extend_from_slice(&show_command.to_le_bytes());
    out.extend_from_slice(&[0; 12]);
    assert_eq!(out.len(), 0x4c);
    out
}

pub(crate) fn wide(text: &str) -> Vec<u8> {
    text.encode_utf16().flat_map(u16::to_le_bytes).collect()
}

pub(crate) fn item(data: &[u8]) -> Vec<u8> {
    let mut out = ((data.len() + 2) as u16).to_le_bytes().to_vec();
    out.extend_from_slice(data);
    out
}

pub(crate) fn id_list(items: &[Vec<u8>]) -> Vec<u8> {
    let body: Vec<u8> = items.iter().flatten().copied().chain([0, 0]).collect();
    let mut out = (body.len() as u16).to_le_bytes().to_vec();
    out.extend_from_slice(&body);
    out
}

pub(crate) fn root_item(clsid: &str) -> Vec<u8> {
    item(&[&[0x1f, 0x50][..], &guid(clsid)].concat())
}

pub(crate) fn drive_item(name: &str) -> Vec<u8> {
    let mut data = vec![0x2f];
    data.extend_from_slice(name.as_bytes());
    data.resize(23, 0);
    item(&data)
}

fn file_entry(kind: u8, name: &[u8], extension: &[u8]) -> Vec<u8> {
    let mut data = vec![kind, 0];
    data.extend_from_slice(&0u32.to_le_bytes());
    data.extend_from_slice(&[0; 4]);
    data.extend_from_slice(&0x10u16.to_le_bytes());
    data.extend_from_slice(name);
    data.push(0);
    if data.len() % 2 == 1 {
        data.push(0);
    }
    data.extend_from_slice(extension);
    item(&data)
}

pub(crate) fn folder_item(name: &str) -> Vec<u8> {
    file_entry(0x31, name.as_bytes(), &[])
}

pub(crate) fn file_item(name: &str) -> Vec<u8> {
    file_entry(0x32, name.as_bytes(), &[])
}

pub(crate) fn raw_name_item(kind: u8, name: &[u8]) -> Vec<u8> {
    file_entry(kind, name, &[])
}

pub(crate) fn unicode_folder_item(name: &str) -> Vec<u8> {
    let wide_name = wide(name);
    let mut data = vec![0x35, 0];
    data.extend_from_slice(&[0; 8]);
    data.extend_from_slice(&0x10u16.to_le_bytes());
    data.extend_from_slice(&wide_name);
    data.extend_from_slice(&[0, 0]);
    item(&data)
}

pub(crate) fn file_item_with_long_name(short: &str, long: &str) -> Vec<u8> {
    let mut block = Vec::new();
    block.extend_from_slice(&[0, 0]);
    block.extend_from_slice(&3u16.to_le_bytes());
    block.extend_from_slice(&0xbeef0004u32.to_le_bytes());
    block.extend_from_slice(&[0; 8]);
    block.extend_from_slice(&20u16.to_le_bytes());
    block.extend_from_slice(&[0; 2]);
    block.extend_from_slice(&wide(long));
    block.extend_from_slice(&[0, 0]);
    block.extend_from_slice(&0u16.to_le_bytes());
    let size = block.len() as u16;
    block[..2].copy_from_slice(&size.to_le_bytes());
    file_entry(0x32, short.as_bytes(), &block)
}

pub(crate) struct LinkInfoStrings<'a> {
    pub base_ansi: Option<&'a [u8]>,
    pub base_wide: Option<&'a str>,
    pub suffix_ansi: &'a [u8],
    pub suffix_wide: Option<&'a str>,
}

pub(crate) fn local_link_info(strings: &LinkInfoStrings<'_>) -> Vec<u8> {
    let unicode = strings.base_wide.is_some() || strings.suffix_wide.is_some();
    let header_size: usize = if unicode { 0x24 } else { 0x1c };
    let mut body = Vec::new();
    let place = |body: &mut Vec<u8>, bytes: &[u8]| {
        let at = header_size + body.len();
        body.extend_from_slice(bytes);
        at as u32
    };
    let volume = place(
        &mut body,
        &[0x10, 0, 0, 0, 3, 0, 0, 0, 0, 0, 0, 0, 0x10, 0, 0, 0, 0],
    );
    let base_ansi = match strings.base_ansi {
        Some(bytes) => place(&mut body, &[bytes, &[0]].concat()),
        None => 0,
    };
    let suffix_ansi = place(&mut body, &[strings.suffix_ansi, &[0]].concat());
    let base_wide = strings.base_wide.map_or(0, |text| {
        place(&mut body, &[wide(text), vec![0, 0]].concat())
    });
    let suffix_wide = strings.suffix_wide.map_or(0, |text| {
        place(&mut body, &[wide(text), vec![0, 0]].concat())
    });
    let mut out = Vec::new();
    out.extend_from_slice(&((header_size + body.len()) as u32).to_le_bytes());
    out.extend_from_slice(&(header_size as u32).to_le_bytes());
    out.extend_from_slice(&1u32.to_le_bytes());
    out.extend_from_slice(&volume.to_le_bytes());
    out.extend_from_slice(&base_ansi.to_le_bytes());
    out.extend_from_slice(&0u32.to_le_bytes());
    out.extend_from_slice(&suffix_ansi.to_le_bytes());
    if unicode {
        out.extend_from_slice(&base_wide.to_le_bytes());
        out.extend_from_slice(&suffix_wide.to_le_bytes());
    }
    out.extend_from_slice(&body);
    out
}

pub(crate) fn network_link_info(share: &str, suffix: &str, unicode_share: bool) -> Vec<u8> {
    let header_size = 0x1cusize;
    let mut link = Vec::new();
    let link_size = if unicode_share { 0x1cusize } else { 0x14 };
    let share_at = link_size;
    let mut share_bytes = share.as_bytes().to_vec();
    share_bytes.push(0);
    let wide_at = share_at + share_bytes.len();
    link.extend_from_slice(&0u32.to_le_bytes());
    link.extend_from_slice(&2u32.to_le_bytes());
    link.extend_from_slice(&(share_at as u32).to_le_bytes());
    link.extend_from_slice(&0u32.to_le_bytes());
    link.extend_from_slice(&0x0002_0000u32.to_le_bytes());
    if unicode_share {
        link.extend_from_slice(&(wide_at as u32).to_le_bytes());
        link.extend_from_slice(&0u32.to_le_bytes());
    }
    link.extend_from_slice(&share_bytes);
    if unicode_share {
        link.extend_from_slice(&wide(share));
        link.extend_from_slice(&[0, 0]);
    }
    let link_total = link.len() as u32;
    link[..4].copy_from_slice(&link_total.to_le_bytes());
    let suffix_at = header_size + link.len();
    let mut out = Vec::new();
    out.extend_from_slice(&((suffix_at + suffix.len() + 1) as u32).to_le_bytes());
    out.extend_from_slice(&(header_size as u32).to_le_bytes());
    out.extend_from_slice(&2u32.to_le_bytes());
    out.extend_from_slice(&0u32.to_le_bytes());
    out.extend_from_slice(&0u32.to_le_bytes());
    out.extend_from_slice(&(header_size as u32).to_le_bytes());
    out.extend_from_slice(&(suffix_at as u32).to_le_bytes());
    out.extend_from_slice(&link);
    out.extend_from_slice(suffix.as_bytes());
    out.push(0);
    out
}

pub(crate) fn string_entry(text: &str, unicode: bool) -> Vec<u8> {
    match unicode {
        true => [
            (text.encode_utf16().count() as u16).to_le_bytes().to_vec(),
            wide(text),
        ]
        .concat(),
        false => [
            (text.len() as u16).to_le_bytes().to_vec(),
            text.as_bytes().to_vec(),
        ]
        .concat(),
    }
}

pub(crate) fn raw_string_entry(bytes: &[u8]) -> Vec<u8> {
    [(bytes.len() as u16).to_le_bytes().to_vec(), bytes.to_vec()].concat()
}

pub(crate) fn environment_block(signature: u32, ansi: &str, wide_text: &str) -> Vec<u8> {
    let mut out = Vec::new();
    out.extend_from_slice(&0x314u32.to_le_bytes());
    out.extend_from_slice(&signature.to_le_bytes());
    let mut ansi_field = ansi.as_bytes().to_vec();
    ansi_field.resize(260, 0);
    out.extend_from_slice(&ansi_field);
    let mut wide_field = wide(wide_text);
    wide_field.resize(520, 0);
    out.extend_from_slice(&wide_field);
    out
}

pub(crate) fn known_folder_block(id: &str, offset: u32) -> Vec<u8> {
    let mut out = Vec::new();
    out.extend_from_slice(&0x1cu32.to_le_bytes());
    out.extend_from_slice(&0xa000_000bu32.to_le_bytes());
    out.extend_from_slice(&guid(id));
    out.extend_from_slice(&offset.to_le_bytes());
    out
}

pub(crate) fn assemble(header: Vec<u8>, sections: &[Vec<u8>], extra: &[Vec<u8>]) -> Vec<u8> {
    let mut out = header;
    for section in sections {
        out.extend_from_slice(section);
    }
    for block in extra {
        out.extend_from_slice(block);
    }
    out.extend_from_slice(&0u32.to_le_bytes());
    out
}
