use crate::bytes::{slice, u16_at, u32_at};
use crate::error::{Error, Result};
use crate::executable::Executable;

pub(crate) const RT_ICON: u16 = 3;
pub(crate) const RT_GROUP_ICON: u16 = 14;
pub(crate) const RT_VERSION: u16 = 16;

const DIRECTORY_SIZE: usize = 16;
const ENTRY_SIZE: usize = 8;
const SUBDIRECTORY: u32 = 0x8000_0000;
pub(crate) const LARGEST: u32 = 16 << 20;

#[derive(Clone, Copy, Debug)]
pub(crate) struct Leaf {
    pub(crate) id: Option<u16>,
    address: u32,
    pub(crate) size: u32,
}

pub(crate) struct Resources<'a> {
    root: &'a [u8],
    executable: &'a Executable<'a>,
}

impl<'a> Resources<'a> {
    pub(crate) fn new(root: &'a [u8], executable: &'a Executable<'a>) -> Resources<'a> {
        Resources { root, executable }
    }

    pub(crate) fn entries(&self, kind: u16) -> Result<Vec<Leaf>> {
        let Some(names) = self
            .directory(0)?
            .into_iter()
            .find(|(id, _)| *id == Some(kind))
            .map(|(_, offset)| offset)
        else {
            return Ok(Vec::new());
        };
        let Some(names) = subdirectory(names) else {
            return Ok(Vec::new());
        };
        let mut leaves = Vec::new();
        for (id, offset) in self.directory(names)? {
            let Some(languages) = subdirectory(offset) else {
                continue;
            };
            if self.count(languages)? == 0 {
                continue;
            }
            let (_, data) = self.entry(languages, 0)?;
            if subdirectory(data).is_some() {
                continue;
            }
            let data = data as usize;
            leaves.push(Leaf {
                id,
                address: u32_at(self.root, data)?,
                size: u32_at(self.root, data + 4)?,
            });
        }
        Ok(leaves)
    }

    pub(crate) fn data(&self, leaf: &Leaf) -> Result<Vec<u8>> {
        if leaf.size > LARGEST {
            return Err(Error::TooLarge(leaf.size));
        }
        let offset = self.executable.file_offset(leaf.address)?;
        Ok(slice(self.executable.bytes(), offset, leaf.size as usize)?.to_vec())
    }

    fn directory(&self, offset: u32) -> Result<Vec<(Option<u16>, u32)>> {
        (0..self.count(offset)?)
            .map(|index| self.entry(offset, index))
            .collect()
    }

    fn count(&self, directory: u32) -> Result<usize> {
        let directory = directory as usize;
        let named = usize::from(u16_at(self.root, directory + 12)?);
        let numbered = usize::from(u16_at(self.root, directory + 14)?);
        Ok(named + numbered)
    }

    fn entry(&self, directory: u32, index: usize) -> Result<(Option<u16>, u32)> {
        let at = directory as usize + DIRECTORY_SIZE + index * ENTRY_SIZE;
        let name = u32_at(self.root, at)?;
        let target = u32_at(self.root, at + 4)?;
        let id = match name & SUBDIRECTORY {
            0 => u16::try_from(name).ok(),
            _ => None,
        };
        Ok((id, target))
    }
}

fn subdirectory(offset: u32) -> Option<u32> {
    (offset & SUBDIRECTORY != 0).then_some(offset & !SUBDIRECTORY)
}
