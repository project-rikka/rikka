use crate::bytes::{slice_at, u32_at};
use crate::error::{Error, Result};

pub(crate) const HEADER_SIZE: usize = 0x4c;
const LINK_CLSID: [u8; 16] = [
    0x01, 0x14, 0x02, 0x00, 0x00, 0x00, 0x00, 0x00, 0xc0, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x46,
];

pub(crate) const HAS_ID_LIST: u32 = 1 << 0;
pub(crate) const HAS_LINK_INFO: u32 = 1 << 1;
pub(crate) const HAS_NAME: u32 = 1 << 2;
pub(crate) const HAS_RELATIVE_PATH: u32 = 1 << 3;
pub(crate) const HAS_WORKING_DIR: u32 = 1 << 4;
pub(crate) const HAS_ARGUMENTS: u32 = 1 << 5;
pub(crate) const HAS_ICON_LOCATION: u32 = 1 << 6;
pub(crate) const IS_UNICODE: u32 = 1 << 7;
pub(crate) const FORCE_NO_LINK_INFO: u32 = 1 << 8;

#[derive(Clone, Copy, Debug)]
pub(crate) struct Header {
    pub flags: u32,
    pub icon_index: i32,
    pub show_command: u32,
}

impl Header {
    pub(crate) fn parse(data: &[u8]) -> Result<Header> {
        if u32_at(data, 0) != Some(HEADER_SIZE as u32) || slice_at(data, 4, 16) != Some(&LINK_CLSID)
        {
            return Err(Error::NotShortcut);
        }
        let truncated = Error::Truncated { what: "header" };
        Ok(Header {
            flags: u32_at(data, 20).ok_or(truncated)?,
            icon_index: u32_at(data, 56).ok_or(truncated)? as i32,
            show_command: u32_at(data, 60).ok_or(truncated)?,
        })
    }
}
