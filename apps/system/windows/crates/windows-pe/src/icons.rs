use std::cmp::Reverse;
use std::collections::HashMap;

use crate::bytes::{slice_at, u16_at};
use crate::dib::{self, MAX_SIDE};
use crate::error::{Error, Result};
use crate::resources::{Resource, ResourceName};

const PNG_SIGNATURE: &[u8] = b"\x89PNG\r\n\x1a\n";
const MAX_GROUP_IMAGES: usize = 256;
const GROUP_HEADER: usize = 6;
const GROUP_ENTRY: usize = 14;
const ICO_ENTRY: usize = 16;
const ICON_KIND: u16 = 1;
const LARGEST_SIDE: u32 = 256;
const PNG_ALLOC_LIMIT: u64 = 64 * 1024 * 1024;
const PALETTE_DEPTH: u16 = 8;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Rgba {
    pub width: u32,
    pub height: u32,
    pub pixels: Vec<u8>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct IconImage<'a> {
    pub width: u32,
    pub height: u32,
    pub bit_depth: u16,
    pub data: &'a [u8],
}

impl IconImage<'_> {
    #[must_use]
    pub fn is_png(&self) -> bool {
        self.data.starts_with(PNG_SIGNATURE)
    }

    pub fn decode(&self) -> Result<Rgba> {
        match self.is_png() {
            true => decode_png(self.data),
            false => dib::decode(self.data),
        }
    }

    fn side(&self) -> u32 {
        self.width.max(self.height)
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct IconGroup<'a> {
    pub name: ResourceName,
    pub language: u16,
    images: Vec<IconImage<'a>>,
}

impl<'a> IconGroup<'a> {
    pub(crate) fn from_resource(
        icons: &HashMap<u32, Vec<&Resource<'a>>>,
        group: &Resource<'a>,
    ) -> Option<IconGroup<'a>> {
        let data = group.data;
        if u16_at(data, 2)? != ICON_KIND {
            return None;
        }
        let count = usize::from(u16_at(data, 4)?).min(MAX_GROUP_IMAGES);
        let entries = slice_at(data, GROUP_HEADER, count * GROUP_ENTRY)?;
        let images: Vec<IconImage<'a>> = entries
            .as_chunks::<GROUP_ENTRY>()
            .0
            .iter()
            .filter_map(|entry| {
                let id = u32::from(u16_at(entry, 12)?);
                let icon = icons
                    .get(&id)?
                    .iter()
                    .min_by_key(|icon| icon.language != group.language)?;
                let side = |raw: u8| match raw {
                    0 => LARGEST_SIDE,
                    side => u32::from(side),
                };
                Some(IconImage {
                    width: side(entry[0]),
                    height: side(entry[1]),
                    bit_depth: u16_at(entry, 6)?,
                    data: icon.data,
                })
            })
            .collect();
        (!images.is_empty()).then(|| IconGroup {
            name: group.name.clone(),
            language: group.language,
            images,
        })
    }

    #[must_use]
    pub fn images(&self) -> &[IconImage<'a>] {
        &self.images
    }

    #[must_use]
    pub fn best(&self, size: u32) -> Option<&IconImage<'a>> {
        self.ranked(size).into_iter().next()
    }

    pub fn rgba(&self, size: u32) -> Result<Rgba> {
        let mut failure = Error::IconGroupEmpty;
        for image in self.ranked(size) {
            match image.decode() {
                Ok(pixels) => return Ok(pixels),
                Err(error) => failure = error,
            }
        }
        Err(failure)
    }

    #[must_use]
    pub fn to_ico(&self) -> Vec<u8> {
        let mut out = Vec::new();
        out.extend_from_slice(&0u16.to_le_bytes());
        out.extend_from_slice(&ICON_KIND.to_le_bytes());
        out.extend_from_slice(&(self.images.len() as u16).to_le_bytes());
        let mut offset = GROUP_HEADER + ICO_ENTRY * self.images.len();
        for image in &self.images {
            let colors = match image.bit_depth {
                depth if depth >= PALETTE_DEPTH => 0,
                depth => 1u16 << depth,
            };
            out.push(image.width as u8);
            out.push(image.height as u8);
            out.push(colors as u8);
            out.push(0);
            out.extend_from_slice(&1u16.to_le_bytes());
            out.extend_from_slice(&image.bit_depth.to_le_bytes());
            out.extend_from_slice(&(image.data.len() as u32).to_le_bytes());
            out.extend_from_slice(&(offset as u32).to_le_bytes());
            offset += image.data.len();
        }
        for image in &self.images {
            out.extend_from_slice(image.data);
        }
        out
    }

    fn ranked(&self, size: u32) -> Vec<&IconImage<'a>> {
        let mut ranked: Vec<_> = self.images.iter().collect();
        ranked.sort_by_key(|image| {
            (
                image.side() < size,
                image.side().abs_diff(size),
                Reverse(image.bit_depth),
            )
        });
        ranked
    }
}

pub(crate) fn decode_png(data: &[u8]) -> Result<Rgba> {
    let image = rikka_image::read(data)
        .format(rikka_image::Format::Png)
        .max_dimensions(MAX_SIDE, MAX_SIDE)
        .max_alloc(PNG_ALLOC_LIMIT)
        .decode()
        .map_err(|error| Error::IconPng(error.to_string()))?;
    let (width, height) = image.dimensions();
    Ok(Rgba {
        width,
        height,
        pixels: image.into_rgba8(),
    })
}
