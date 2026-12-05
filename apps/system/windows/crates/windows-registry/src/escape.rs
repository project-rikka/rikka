use std::fmt::{self, Write as _};

const C_ESCAPES: &[u8; 32] = b".......abtnvfr.............e....";

const UTF8_MASKS: [u32; 4] = [0x7f, 0x1f, 0x0f, 0x07];

const UTF8_MINIMUMS: [u32; 4] = [0, 0x80, 0x800, 0x10000];

const UNICODE_MAX: u32 = 0x10_ffff;

const HEX_ESCAPE_DIGITS: usize = 4;

const OCTAL_ESCAPE_DIGITS: usize = 3;

pub(crate) struct Parsed {
    pub(crate) units: Vec<u16>,
    pub(crate) consumed: usize,
}

pub(crate) fn parse(bytes: &[u8], end: Option<u8>) -> Option<Parsed> {
    let mut units = Vec::new();
    let mut index = 0;
    while let Some(&byte) = bytes.get(index) {
        if Some(byte) == end {
            return Some(Parsed {
                units,
                consumed: index + 1,
            });
        }
        if byte == b'\\' {
            index += 1;
            let escaped = *bytes.get(index)?;
            let control = match escaped {
                b'a' => Some(0x07),
                b'b' => Some(0x08),
                b'e' => Some(0x1b),
                b'f' => Some(0x0c),
                b'n' => Some(0x0a),
                b'r' => Some(0x0d),
                b't' => Some(0x09),
                b'v' => Some(0x0b),
                _ => None,
            };
            if let Some(control) = control {
                units.push(control);
                index += 1;
                continue;
            }
            if escaped == b'x' {
                index += 1;
                let (value, digits) = number(&bytes[index..], HEX_ESCAPE_DIGITS, 16);
                index += digits;
                units.push(if digits == 0 { u16::from(b'x') } else { value });
                continue;
            }
            if matches!(escaped, b'0'..=b'7') {
                let (value, digits) = number(&bytes[index..], OCTAL_ESCAPE_DIGITS, 8);
                index += digits;
                units.push(value);
                continue;
            }
        }
        index += utf8(&bytes[index..], &mut units);
    }
    match end {
        Some(_) => None,
        None => Some(Parsed {
            units,
            consumed: index,
        }),
    }
}

pub(crate) fn dump(units: &[u16], escape: [u8; 2], out: &mut String) -> Result<usize, fmt::Error> {
    let start = out.len();
    for (index, &unit) in units.iter().enumerate() {
        let next = units.get(index + 1).copied();
        if unit > 127 {
            if next.is_some_and(|next| next < 128 && hex_digit(next as u8).is_some()) {
                write!(out, "\\x{unit:04x}")?;
            } else {
                write!(out, "\\x{unit:x}")?;
            }
            continue;
        }
        let byte = unit as u8;
        if byte < 32 {
            let control = C_ESCAPES[usize::from(byte)];
            if control != b'.' {
                out.push('\\');
                out.push(char::from(control));
            } else if next.is_some_and(|next| (u16::from(b'0')..=u16::from(b'7')).contains(&next)) {
                write!(out, "\\{byte:03o}")?;
            } else {
                write!(out, "\\{byte:o}")?;
            }
            continue;
        }
        if byte == b'\\' || escape.contains(&byte) {
            out.push('\\');
        }
        out.push(char::from(byte));
    }
    Ok(out.len() - start)
}

fn number(bytes: &[u8], limit: usize, radix: u32) -> (u16, usize) {
    let mut value: u16 = 0;
    let mut count = 0;
    while count < limit
        && let Some(digit) = bytes
            .get(count)
            .and_then(|&byte| char::from(byte).to_digit(radix))
    {
        value = value.wrapping_mul(radix as u16).wrapping_add(digit as u16);
        count += 1;
    }
    (value, count)
}

pub(crate) fn hex_digit(byte: u8) -> Option<u16> {
    char::from(byte).to_digit(16).map(|digit| digit as u16)
}

fn utf8(bytes: &[u8], units: &mut Vec<u16>) -> usize {
    let lead = bytes[0];
    if lead < 0x80 {
        units.push(u16::from(lead));
        return 1;
    }
    let length = match lead {
        0xc0..=0xdf => 1,
        0xe0..=0xef => 2,
        0xf0..=0xf7 => 3,
        _ => return 1,
    };
    let mut code = u32::from(lead) & UTF8_MASKS[length];
    let mut index = 1;
    for _ in 0..length {
        match bytes.get(index) {
            Some(&next) if next ^ 0x80 < 0x40 => {
                code = (code << 6) | u32::from(next ^ 0x80);
                index += 1;
            }
            _ => return index,
        }
    }
    if code < UTF8_MINIMUMS[length] || code > UNICODE_MAX {
        return index;
    }
    match char::from_u32(code) {
        Some(character) => {
            let mut buffer = [0; 2];
            units.extend_from_slice(character.encode_utf16(&mut buffer));
        }
        None => units.push(code as u16),
    }
    index
}
