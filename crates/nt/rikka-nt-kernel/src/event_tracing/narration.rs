use std::fmt::Write;

use rikka_nt_abi::Guid;
use rikka_nt_etl::Enabled;
use tracing::Level;

use crate::security::Sid;

const TARGET: &str = "rikka_nt::events";

pub(super) fn wish() -> Option<Enabled> {
    const DETAILED: u8 = 5;
    is_on().then_some(Enabled {
        level: DETAILED,
        ..Enabled::ALL
    })
}

fn is_on() -> bool {
    tracing::enabled!(target: TARGET, Level::TRACE)
}

pub(crate) fn tell(provider: &[u8; 16], number: u16, schema: &[u8], traits: &[u8], data: &[u8]) {
    if !is_on() {
        return;
    }
    let provider = name_of(traits).unwrap_or_else(|| Guid(*provider).to_string());
    let (event, fields) =
        described(schema, data).unwrap_or_else(|| (number.to_string(), texts(data).join(" | ")));
    if schema.is_empty() && fields.is_empty() {
        return;
    }
    let fields: String = fields
        .chars()
        .filter(|letter| !letter.is_control())
        .collect();
    tracing::trace!(target: TARGET, "{provider} {event}: {fields}");
}

fn name_of(traits: &[u8]) -> Option<String> {
    const NAME_AT: usize = 2;
    Cursor(traits.get(NAME_AT..)?).text()
}

fn texts(data: &[u8]) -> Vec<String> {
    const SHORTEST: usize = 3;
    let (units, _) = data.as_chunks();
    let units: Vec<u16> = units.iter().copied().map(u16::from_le_bytes).collect();
    let is_text = |unit: &u16| (0x20..0x7f).contains(unit);
    units
        .split(|unit| !is_text(unit))
        .filter(|run| run.len() >= SHORTEST)
        .map(String::from_utf16_lossy)
        .collect()
}

struct Cursor<'b>(&'b [u8]);

impl<'b> Cursor<'b> {
    fn take(&mut self, len: usize) -> Option<&'b [u8]> {
        let (taken, rest) = self.0.split_at_checked(len)?;
        self.0 = rest;
        Some(taken)
    }

    fn fixed<const LEN: usize>(&mut self) -> Option<[u8; LEN]> {
        self.take(LEN)?.try_into().ok()
    }

    fn text(&mut self) -> Option<String> {
        let len = self.0.iter().position(|byte| *byte == 0)?;
        let text = self.take(len)?;
        self.take(1)?;
        Some(String::from_utf8_lossy(text).into_owned())
    }

    fn wide_text(&mut self) -> Option<String> {
        let (units, _) = self.0.as_chunks();
        let len = units.iter().position(|unit| *unit == [0; 2])?;
        let units: Vec<u16> = units[..len]
            .iter()
            .copied()
            .map(u16::from_le_bytes)
            .collect();
        self.take((len + 1) * size_of::<u16>())?;
        Some(String::from_utf16_lossy(&units))
    }

    fn skip_tags(&mut self) -> Option<()> {
        const GOES_ON: u8 = 0x80;
        while self.fixed::<1>()?[0] & GOES_ON != 0 {}
        Some(())
    }
}

fn described(schema: &[u8], data: &[u8]) -> Option<(String, String)> {
    let mut schema = Cursor(schema);
    schema.take(size_of::<u16>())?;
    schema.skip_tags()?;
    let event = schema.text()?;
    let mut data = Cursor(data);
    let mut told = String::new();
    while let Some(field) = schema.text() {
        let Some(value) = value(&mut schema, &mut data) else {
            break;
        };
        write!(told, "{field}={value} ").ok()?;
    }
    Some((event, told))
}

fn value(schema: &mut Cursor<'_>, data: &mut Cursor<'_>) -> Option<String> {
    const HAS_MORE: u8 = 0x80;
    const KIND: u8 = 0x1f;
    const IS_LIST: u8 = 0x60;
    let [kind] = schema.fixed()?;
    if kind & HAS_MORE != 0 {
        let [form] = schema.fixed()?;
        if form & HAS_MORE != 0 {
            schema.skip_tags()?;
        }
    }
    if kind & IS_LIST != 0 {
        return None;
    }
    Some(match kind & KIND {
        1 => data.wide_text()?,
        2 => data.text()?,
        3 => i8::from_le_bytes(data.fixed()?).to_string(),
        4 => u8::from_le_bytes(data.fixed()?).to_string(),
        5 => i16::from_le_bytes(data.fixed()?).to_string(),
        6 => u16::from_le_bytes(data.fixed()?).to_string(),
        7 => format!("{:#x}", i32::from_le_bytes(data.fixed()?)),
        8 | 20 => format!("{:#x}", u32::from_le_bytes(data.fixed()?)),
        9 => i64::from_le_bytes(data.fixed()?).to_string(),
        10 | 17 | 21 => format!("{:#x}", u64::from_le_bytes(data.fixed()?)),
        11 => f32::from_le_bytes(data.fixed()?).to_string(),
        12 => f64::from_le_bytes(data.fixed()?).to_string(),
        13 => (data.fixed()? != [0; 4]).to_string(),
        15 => Guid(data.fixed()?).to_string(),
        18 => format!("{:?}", data.fixed::<16>()?),
        19 => {
            let len = Sid::len_of(*data.0.first_chunk()?);
            Sid::from_bytes(data.take(len)?).ok()?.to_text()
        }
        22 => {
            let len = u16::from_le_bytes(data.fixed()?);
            texts(data.take(len.into())?).join("?")
        }
        14 | 23 => {
            let len = u16::from_le_bytes(data.fixed()?);
            String::from_utf8_lossy(data.take(len.into())?).into_owned()
        }
        24 => "{".to_owned(),
        _ => return None,
    })
}
