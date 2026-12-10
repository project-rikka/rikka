use crate::error::{Error, Result};

const PACK_LEVEL: i32 = 19;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Encoding {
    #[default]
    Raw,
    Packed,
}

impl Encoding {
    #[must_use]
    pub const fn extension(self) -> &'static str {
        match self {
            Self::Raw => "spv",
            Self::Packed => "spv.zst",
        }
    }

    #[must_use]
    pub const fn shader_type(self) -> &'static str {
        match self {
            Self::Raw => "rikka_spirv::Shader",
            Self::Packed => "rikka_spirv::PackedShader",
        }
    }

    pub(crate) const fn bytes_field(self) -> &'static str {
        match self {
            Self::Raw => "spirv",
            Self::Packed => "packed",
        }
    }

    #[must_use]
    pub fn of_file(name: &str) -> Option<(&str, Self)> {
        [Self::Packed, Self::Raw].into_iter().find_map(|encoding| {
            let stem = name.strip_suffix(encoding.extension())?.strip_suffix('.')?;
            Some((stem, encoding))
        })
    }

    pub fn encode(self, spirv: Vec<u8>) -> Result<Vec<u8>> {
        match self {
            Self::Raw => Ok(spirv),
            Self::Packed => pack(&spirv),
        }
    }

    pub fn decode(self, bytes: Vec<u8>) -> Result<Vec<u8>> {
        match self {
            Self::Raw => Ok(bytes),
            Self::Packed => unpack(&bytes),
        }
    }
}

pub fn pack(spirv: &[u8]) -> Result<Vec<u8>> {
    zstd::bulk::compress(spirv, PACK_LEVEL).map_err(|error| Error::Pack(error.to_string()))
}

pub fn unpack(packed: &[u8]) -> Result<Vec<u8>> {
    let length = zstd::zstd_safe::get_frame_content_size(packed)
        .ok()
        .flatten()
        .and_then(|length| usize::try_from(length).ok())
        .ok_or_else(|| Error::Unpack("not a zstd frame that records its size".to_owned()))?;
    zstd::bulk::decompress(packed, length).map_err(|error| Error::Unpack(error.to_string()))
}
