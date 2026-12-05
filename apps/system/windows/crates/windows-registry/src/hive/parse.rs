use crate::error::{Error, Result};
use crate::escape::{self, hex_digit};
use crate::hive::{Arch, Header, Hive, Item, ItemKind, Section};
use crate::value::{ValueType, to_bytes};

const SIGNATURE: &[u8] = b"WINE REGISTRY Version 2";

const BASE_PREFIX: &[u8] = b";; All keys relative to ";

const ARCH_PREFIX: &[u8] = b"#arch=";

const TIME_PREFIX: &[u8] = b"#time=";

const LINK_OPTION: &[u8] = b"#link";

const STRING_TAGS: [(&[u8], ValueType); 4] = [
    (b"\"", ValueType::SZ),
    (b"str:\"", ValueType::SZ),
    (b"str(2):\"", ValueType::EXPAND_SZ),
    (b"str(7):\"", ValueType::MULTI_SZ),
];

const BINARY_TAG: &[u8] = b"hex:";

const DWORD_TAG: &[u8] = b"dword:";

const TYPED_BINARY_TAG: &[u8] = b"hex(";

struct Line<'a> {
    raw: &'a [u8],
    content: &'a [u8],
}

pub(crate) fn parse(bytes: &[u8]) -> Result<Hive> {
    let lines: Vec<Line<'_>> = bytes
        .split_inclusive(|&byte| byte == b'\n')
        .map(|raw| Line {
            raw,
            content: content(raw),
        })
        .collect();
    let Some(first) = lines.first() else {
        return Err(Error::NotHive);
    };
    if first.content != SIGNATURE {
        return Err(Error::NotHive);
    }
    let mut hive = Hive {
        preamble: first.raw.to_vec(),
        base: None,
        arch: None,
        sections: Vec::new(),
        edit_time: None,
        modified: false,
    };
    let mut pending = Vec::new();
    let mut index = 1;
    while let Some(line) = lines.get(index) {
        let number = index + 1;
        let text = trim_start(line.content);
        index += 1;
        match text.first() {
            Some(b'[') => {
                let (path, seconds) = key_line(&text[1..]).ok_or(Error::Malformed {
                    line: number,
                    reason: "malformed key",
                })?;
                hive.sections.push(Section {
                    leading: std::mem::take(&mut pending),
                    path,
                    header: Header {
                        seconds,
                        raw: Some(line.raw.to_vec()),
                    },
                    items: Vec::new(),
                });
            }
            Some(b'@' | b'"') => {
                let Some(section) = hive.sections.last_mut() else {
                    return Err(Error::Malformed {
                        line: number,
                        reason: "value without key",
                    });
                };
                let mut raw = line.raw.to_vec();
                let parsed =
                    value_line(text, &lines, &mut index, &mut raw).ok_or(Error::Malformed {
                        line: number,
                        reason: "malformed value",
                    })?;
                flush(&mut pending, &mut section.items);
                section.items.push(Item {
                    raw: Some(raw),
                    kind: parsed,
                });
            }
            Some(b'#') => match hive.sections.last_mut() {
                Some(section) => {
                    flush(&mut pending, &mut section.items);
                    section.items.push(Item {
                        raw: Some(line.raw.to_vec()),
                        kind: option(text),
                    });
                }
                None => {
                    if let Some(name) = text.strip_prefix(ARCH_PREFIX) {
                        hive.arch = match name {
                            b"win32" => Some(Arch::Win32),
                            b"win64" => Some(Arch::Win64),
                            _ => hive.arch,
                        };
                    }
                    hive.preamble.append(&mut pending);
                    hive.preamble.extend_from_slice(line.raw);
                }
            },
            _ if hive.sections.is_empty() => {
                if let Some(base) = text.strip_prefix(BASE_PREFIX) {
                    hive.base = escape::parse(base, None).map(|parsed| {
                        String::from_utf16_lossy(&parsed.units)
                            .split('\\')
                            .filter(|component| !component.is_empty())
                            .map(str::to_owned)
                            .collect()
                    });
                }
                if text.is_empty() {
                    pending.extend_from_slice(line.raw);
                } else {
                    hive.preamble.append(&mut pending);
                    hive.preamble.extend_from_slice(line.raw);
                }
            }
            _ => pending.extend_from_slice(line.raw),
        }
    }
    match hive.sections.last_mut() {
        Some(section) => flush(&mut pending, &mut section.items),
        None => hive.preamble.append(&mut pending),
    }
    Ok(hive)
}

fn flush(pending: &mut Vec<u8>, items: &mut Vec<Item>) {
    if !pending.is_empty() {
        items.push(Item {
            raw: Some(std::mem::take(pending)),
            kind: ItemKind::Text,
        });
    }
}

fn content(raw: &[u8]) -> &[u8] {
    let line = raw.strip_suffix(b"\n").unwrap_or(raw);
    line.strip_suffix(b"\r").unwrap_or(line)
}

fn is_space(byte: u8) -> bool {
    matches!(byte, b' ' | b'\t' | b'\n' | b'\x0b' | b'\x0c' | b'\r')
}

fn trim_start(bytes: &[u8]) -> &[u8] {
    let start = bytes
        .iter()
        .position(|&byte| !is_space(byte))
        .unwrap_or(bytes.len());
    &bytes[start..]
}

fn key_line(text: &[u8]) -> Option<(Vec<String>, Option<u32>)> {
    let parsed = escape::parse(text, Some(b']'))?;
    let name = String::from_utf16_lossy(&parsed.units);
    let path = name
        .split('\\')
        .filter(|component| !component.is_empty())
        .map(str::to_owned)
        .collect();
    let rest = trim_start(&text[parsed.consumed..]);
    let digits = rest.iter().take_while(|byte| byte.is_ascii_digit()).count();
    let seconds = std::str::from_utf8(&rest[..digits])
        .ok()
        .and_then(|digits| digits.parse().ok());
    Some((path, seconds))
}

fn option(text: &[u8]) -> ItemKind {
    if let Some(digits) = text.strip_prefix(TIME_PREFIX) {
        let time = digits
            .iter()
            .map_while(|&byte| hex_digit(byte))
            .fold(0_u64, |time, digit| (time << 4) | u64::from(digit));
        return ItemKind::Time(time);
    }
    if text.starts_with(LINK_OPTION) {
        return ItemKind::Link;
    }
    ItemKind::Option
}

fn value_line<'a>(
    text: &'a [u8],
    lines: &[Line<'a>],
    index: &mut usize,
    raw: &mut Vec<u8>,
) -> Option<ItemKind> {
    let (name, mut position) = if text[0] == b'@' {
        (String::new(), 1)
    } else {
        let parsed = escape::parse(&text[1..], Some(b'"'))?;
        (String::from_utf16_lossy(&parsed.units), 1 + parsed.consumed)
    };
    position += text[position..]
        .iter()
        .take_while(|&&byte| is_space(byte))
        .count();
    if text.get(position) != Some(&b'=') {
        return None;
    }
    position += 1;
    let data = trim_start(&text[position..]);
    let (kind, data) = value_data(data, lines, index, raw)?;
    Some(ItemKind::Value { name, kind, data })
}

fn value_data<'a>(
    text: &'a [u8],
    lines: &[Line<'a>],
    index: &mut usize,
    raw: &mut Vec<u8>,
) -> Option<(ValueType, Vec<u8>)> {
    for (tag, kind) in STRING_TAGS {
        if let Some(rest) = text.strip_prefix(tag) {
            let parsed = escape::parse(rest, Some(b'"'))?;
            return Some((kind, to_bytes(parsed.units.into_iter().chain([0]))));
        }
    }
    if let Some(rest) = text.strip_prefix(DWORD_TAG) {
        return Some((ValueType::DWORD, dword(rest).to_le_bytes().to_vec()));
    }
    let (kind, rest) = if let Some(rest) = text.strip_prefix(BINARY_TAG) {
        (ValueType::BINARY, rest)
    } else {
        let rest = text.strip_prefix(TYPED_BINARY_TAG)?;
        let digits = rest
            .iter()
            .take_while(|&&byte| hex_digit(byte).is_some())
            .count();
        let kind = rest[..digits]
            .iter()
            .filter_map(|&byte| hex_digit(byte))
            .fold(0_u64, |kind, digit| {
                kind.saturating_mul(16).saturating_add(u64::from(digit))
            });
        (ValueType(kind as u32), rest[digits..].strip_prefix(b"):")?)
    };
    Some((kind, hex(rest, lines, index, raw)?))
}

fn dword(text: &[u8]) -> u32 {
    let text = trim_start(text);
    let text = text.strip_prefix(b"+").unwrap_or(text);
    let text = match text {
        [b'0', b'x' | b'X', next, ..] if hex_digit(*next).is_some() => &text[2..],
        _ => text,
    };
    text.iter()
        .map_while(|&byte| hex_digit(byte))
        .fold(0_u64, |number, digit| {
            number.saturating_mul(16).saturating_add(u64::from(digit))
        }) as u32
}

fn hex<'a>(
    mut text: &'a [u8],
    lines: &[Line<'a>],
    index: &mut usize,
    raw: &mut Vec<u8>,
) -> Option<Vec<u8>> {
    let mut data = Vec::new();
    loop {
        while let Some(&first) = text.first() {
            if hex_digit(first).is_none() {
                break;
            }
            let digits = match text {
                [b'0', b'x' | b'X', next, ..] if hex_digit(*next).is_some() => &text[2..],
                _ => text,
            };
            let skipped = text.len() - digits.len();
            let count = digits
                .iter()
                .take_while(|&&byte| hex_digit(byte).is_some())
                .count();
            let byte = digits[..count]
                .iter()
                .filter_map(|&byte| hex_digit(byte))
                .try_fold(0_u16, |number, digit| {
                    number
                        .checked_mul(16)
                        .and_then(|number| number.checked_add(digit))
                        .filter(|&number| number <= 0xff)
                })?;
            data.push(byte as u8);
            text = trim_start(&text[skipped + count..]);
            if let Some(rest) = text.strip_prefix(b",") {
                text = trim_start(rest);
            }
        }
        text = trim_start(text);
        match text.first() {
            None => return Some(data),
            Some(b'\\') => {
                let next = lines.get(*index)?;
                *index += 1;
                raw.extend_from_slice(next.raw);
                text = trim_start(next.content);
            }
            Some(_) => return None,
        }
    }
}
