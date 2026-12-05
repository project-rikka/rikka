use crate::bytes::{c_string, slice_at, u32_at, wide_string};
use crate::error::{Error, Result};
use crate::text::Text;

const MIN_HEADER: usize = 0x1c;
const UNICODE_HEADER: usize = 0x24;
const VOLUME_ID_AND_LOCAL_BASE_PATH: u32 = 1 << 0;
const COMMON_NETWORK_RELATIVE_LINK: u32 = 1 << 1;
const NET_NAME_UNICODE_THRESHOLD: u32 = 0x14;

const FLAGS: usize = 8;
const LOCAL_BASE_PATH: usize = 16;
const NETWORK_LINK: usize = 20;
const COMMON_PATH_SUFFIX: usize = 24;
const LOCAL_BASE_PATH_UNICODE: usize = 28;
const COMMON_PATH_SUFFIX_UNICODE: usize = 32;
const NET_NAME: usize = 8;
const NET_NAME_UNICODE: usize = 20;

#[derive(Default)]
pub(crate) struct LinkInfo<'a> {
    pub local_base_path: Option<Text<'a>>,
    pub network_name: Option<Text<'a>>,
    pub common_path_suffix: Option<Text<'a>>,
}

pub(crate) fn read(data: &[u8], at: usize) -> Result<(LinkInfo<'_>, usize)> {
    let truncated = Error::Truncated { what: "link info" };
    let size = u32_at(data, at).ok_or(truncated)? as usize;
    let info = slice_at(data, at, size).ok_or(truncated)?;
    let damaged = Error::Damaged { what: "link info" };
    let header_size = u32_at(info, 4).ok_or(damaged)? as usize;
    if size < MIN_HEADER || header_size < MIN_HEADER || header_size > size {
        return Err(damaged);
    }
    let flags = u32_at(info, FLAGS).ok_or(damaged)?;
    let unicode = header_size >= UNICODE_HEADER;
    let field = |at: usize| {
        u32_at(info, at)
            .ok_or(damaged)
            .map(|offset| offset as usize)
    };
    let string = |ansi: usize, wide: Option<usize>| -> Result<Option<Text<'_>>> {
        if let Some(offset) = wide.filter(|offset| *offset != 0) {
            return Ok(Some(Text::Wide(wide_string(info, offset).ok_or(damaged)?)));
        }
        match ansi {
            0 => Ok(None),
            offset => Ok(Some(Text::Ansi(c_string(info, offset).ok_or(damaged)?))),
        }
    };
    let mut link_info = LinkInfo::default();
    if flags & VOLUME_ID_AND_LOCAL_BASE_PATH != 0 {
        let wide = if unicode {
            Some(field(LOCAL_BASE_PATH_UNICODE)?)
        } else {
            None
        };
        link_info.local_base_path = string(field(LOCAL_BASE_PATH)?, wide)?;
    }
    let suffix_wide = if unicode {
        Some(field(COMMON_PATH_SUFFIX_UNICODE)?)
    } else {
        None
    };
    link_info.common_path_suffix = string(field(COMMON_PATH_SUFFIX)?, suffix_wide)?;
    if flags & COMMON_NETWORK_RELATIVE_LINK != 0 {
        link_info.network_name = network_name(info, field(NETWORK_LINK)?)?;
    }
    Ok((link_info, at + size))
}

fn network_name(info: &[u8], offset: usize) -> Result<Option<Text<'_>>> {
    if offset == 0 {
        return Ok(None);
    }
    let damaged = Error::Damaged { what: "link info" };
    let link = info.get(offset..).ok_or(damaged)?;
    let name = u32_at(link, NET_NAME).ok_or(damaged)?;
    if name > NET_NAME_UNICODE_THRESHOLD {
        let wide = u32_at(link, NET_NAME_UNICODE).ok_or(damaged)? as usize;
        if wide != 0 {
            return Ok(Some(Text::Wide(wide_string(link, wide).ok_or(damaged)?)));
        }
    }
    match name {
        0 => Ok(None),
        name => Ok(Some(Text::Ansi(
            c_string(link, name as usize).ok_or(damaged)?,
        ))),
    }
}
