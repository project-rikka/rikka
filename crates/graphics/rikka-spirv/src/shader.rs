use crate::encoding::{Encoding, unpack};
use crate::error::Result;
use crate::reflect::reflect;
use crate::words::words;

pub const ENTRY_POINT: &str = "main";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Shader {
    pub spirv: &'static [u8],
    pub hash: u64,
    pub uses_storage_images: bool,
    pub push_bytes: u32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PackedShader {
    pub packed: &'static [u8],
    pub hash: u64,
    pub uses_storage_images: bool,
    pub push_bytes: u32,
}

impl PackedShader {
    #[must_use]
    pub fn spirv(&self) -> Vec<u8> {
        unpack(self.packed).expect("built-in SPIR-V is packed at build time")
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Facts {
    pub hash: u64,
    pub uses_storage_images: bool,
    pub push_bytes: u32,
}

impl Facts {
    pub fn of(spirv: &[u8]) -> Result<Self> {
        let reflection = reflect(&words(spirv)?, ENTRY_POINT)?;
        Ok(Self {
            hash: content_hash(spirv),
            uses_storage_images: reflection.uses_storage_images(),
            push_bytes: reflection.push_size,
        })
    }

    #[must_use]
    pub fn declaration(&self, encoding: Encoding, included: &str) -> String {
        format!(
            "{} {{ {}: include_bytes!({included:?}), hash: {:#018x}, \
             uses_storage_images: {}, push_bytes: {} }}",
            encoding.shader_type(),
            encoding.bytes_field(),
            self.hash,
            self.uses_storage_images,
            self.push_bytes
        )
    }
}

#[must_use]
pub fn content_hash(spirv: &[u8]) -> u64 {
    rikka_types::fnv1a(spirv)
}
