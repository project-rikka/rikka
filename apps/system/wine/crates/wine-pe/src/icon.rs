use std::collections::HashMap;

use crate::bytes::{slice, u16_at};
use crate::error::{Error, Result};
use crate::resources::{LARGEST, Leaf, RT_ICON, Resources};

const GROUP_HEADER: usize = 6;
const GROUP_ENTRY: usize = 14;
const FILE_ENTRY: usize = 16;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum IconChoice {
    Index(usize),
    Id(u16),
}

impl IconChoice {
    #[must_use]
    pub fn from_location(index: i32) -> IconChoice {
        match usize::try_from(index) {
            Ok(index) => IconChoice::Index(index),
            Err(_) => IconChoice::Id(u16::try_from(index.unsigned_abs()).unwrap_or(u16::MAX)),
        }
    }
}

struct Image {
    header: [u8; 12],
    data: Vec<u8>,
}

pub(crate) fn assemble(resources: &Resources<'_>, group: &[u8]) -> Result<Vec<u8>> {
    let count = usize::from(u16_at(group, 4)?);
    let mut leaves: HashMap<u16, Leaf> = HashMap::new();
    for leaf in resources.entries(RT_ICON)? {
        if let Some(id) = leaf.id {
            leaves.entry(id).or_insert(leaf);
        }
    }
    let mut total: u32 = 0;
    let mut images = Vec::with_capacity(count);
    for index in 0..count {
        let at = GROUP_HEADER + index * GROUP_ENTRY;
        let entry = slice(group, at, GROUP_ENTRY)?;
        let id = u16_at(entry, 12)?;
        let Some(leaf) = leaves.get(&id) else {
            continue;
        };
        total = total.saturating_add(leaf.size);
        if total > LARGEST {
            return Err(Error::TooLarge(total));
        }
        let data = resources.data(leaf)?;
        let mut header = [0; 12];
        header.copy_from_slice(&entry[..12]);
        let size = u32::try_from(data.len()).unwrap_or(u32::MAX);
        header[8..12].copy_from_slice(&size.to_le_bytes());
        images.push(Image { header, data });
    }
    let mut file = Vec::new();
    file.extend_from_slice(&0_u16.to_le_bytes());
    file.extend_from_slice(&1_u16.to_le_bytes());
    file.extend_from_slice(
        &u16::try_from(images.len())
            .unwrap_or(u16::MAX)
            .to_le_bytes(),
    );
    let mut offset = GROUP_HEADER + images.len() * FILE_ENTRY;
    for image in &images {
        file.extend_from_slice(&image.header);
        file.extend_from_slice(&u32::try_from(offset).unwrap_or(u32::MAX).to_le_bytes());
        offset += image.data.len();
    }
    for image in images {
        file.extend_from_slice(&image.data);
    }
    Ok(file)
}
