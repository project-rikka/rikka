use crate::bytes::{decode_wide, slice_at, u16_at};
use crate::error::{Error, Result};
use crate::header::{
    HAS_ARGUMENTS, HAS_ICON_LOCATION, HAS_NAME, HAS_RELATIVE_PATH, HAS_WORKING_DIR, IS_UNICODE,
};
use crate::text::Text;

#[derive(Default)]
pub(crate) struct StringData<'a> {
    pub name: Option<Text<'a>>,
    pub relative_path: Option<Text<'a>>,
    pub working_directory: Option<Text<'a>>,
    pub arguments: Option<Text<'a>>,
    pub icon_location: Option<Text<'a>>,
}

pub(crate) fn read(data: &[u8], at: usize, flags: u32) -> Result<(StringData<'_>, usize)> {
    let mut at = at;
    let mut next = |flag: u32| -> Result<Option<Text<'_>>> {
        if flags & flag == 0 {
            return Ok(None);
        }
        let truncated = Error::Truncated {
            what: "string data",
        };
        let count = usize::from(u16_at(data, at).ok_or(truncated)?);
        let unicode = flags & IS_UNICODE != 0;
        let length = if unicode { count * 2 } else { count };
        let bytes = slice_at(data, at + 2, length).ok_or(truncated)?;
        at += 2 + length;
        Ok(Some(match unicode {
            true => Text::Wide(decode_wide(bytes, true)),
            false => Text::Ansi(bytes.split(|byte| *byte == 0).next().unwrap_or_default()),
        }))
    };
    let strings = StringData {
        name: next(HAS_NAME)?,
        relative_path: next(HAS_RELATIVE_PATH)?,
        working_directory: next(HAS_WORKING_DIR)?,
        arguments: next(HAS_ARGUMENTS)?,
        icon_location: next(HAS_ICON_LOCATION)?,
    };
    Ok((strings, at))
}
