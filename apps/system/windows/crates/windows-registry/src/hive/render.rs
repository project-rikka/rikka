use std::fmt::{self, Write as _};

use jiff::Timestamp;

use crate::escape;
use crate::value::{ValueType, to_units};

const TICKS_PER_SECOND: i128 = 10_000_000;

const NANOSECONDS_PER_TICK: i128 = 100;

const TICKS_1601_TO_1970: i128 = 116_444_736_000_000_000;

const HEX_LINE_LIMIT: usize = 76;

const KEY_ESCAPES: [u8; 2] = *b"[]";

const NAME_ESCAPES: [u8; 2] = *b"\"\"";

pub(crate) fn file_time(time: Timestamp) -> u64 {
    let ticks = time.as_nanosecond() / NANOSECONDS_PER_TICK + TICKS_1601_TO_1970;
    ticks.clamp(0, i128::from(u64::MAX)) as u64
}

pub(crate) fn unix_seconds(file_time: u64) -> u32 {
    ((i128::from(file_time) - TICKS_1601_TO_1970) / TICKS_PER_SECOND) as u32
}

pub(crate) fn header(path: &[String], seconds: u32, out: &mut String) -> fmt::Result {
    out.push('[');
    for (index, component) in path.iter().enumerate() {
        if index > 0 {
            out.push_str("\\\\");
        }
        let units: Vec<u16> = component.encode_utf16().collect();
        escape::dump(&units, KEY_ESCAPES, out)?;
    }
    writeln!(out, "] {seconds}")
}

pub(crate) fn time(file_time: u64, out: &mut String) -> fmt::Result {
    writeln!(
        out,
        "#time={:x}{:08x}",
        file_time >> 32,
        file_time & 0xffff_ffff
    )
}

pub(crate) fn value(name: &str, kind: ValueType, data: &[u8], out: &mut String) -> fmt::Result {
    let mut count = if name.is_empty() {
        out.push_str("@=");
        2
    } else {
        out.push('"');
        let units: Vec<u16> = name.encode_utf16().collect();
        let escaped = escape::dump(&units, NAME_ESCAPES, out)?;
        out.push_str("\"=");
        1 + escaped + 2
    };
    match kind {
        ValueType::SZ | ValueType::EXPAND_SZ | ValueType::MULTI_SZ => {
            if let Some(units) = to_units(data)
                && let Some((&0, body)) = units.split_last()
            {
                if kind != ValueType::SZ {
                    write!(out, "str({:x}):", kind.0)?;
                }
                out.push('"');
                escape::dump(body, NAME_ESCAPES, out)?;
                out.push_str("\"\n");
                return Ok(());
            }
        }
        ValueType::DWORD => {
            if let Ok(bytes) = <[u8; 4]>::try_from(data) {
                return writeln!(out, "dword:{:08x}", u32::from_le_bytes(bytes));
            }
        }
        _ => {}
    }
    let tag_start = out.len();
    if kind == ValueType::BINARY {
        out.push_str("hex:");
    } else {
        write!(out, "hex({:x}):", kind.0)?;
    }
    count += out.len() - tag_start;
    for (index, byte) in data.iter().enumerate() {
        write!(out, "{byte:02x}")?;
        count += 2;
        if index + 1 < data.len() {
            out.push(',');
            count += 1;
            if count > HEX_LINE_LIMIT {
                out.push_str("\\\n  ");
                count = 2;
            }
        }
    }
    out.push('\n');
    Ok(())
}
