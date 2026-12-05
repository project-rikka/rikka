use std::collections::HashMap;

use crate::bytes::{slice_at, u16_at, u32_at, utf16_until_nul};
use crate::error::{Error, Result};
use crate::icons::IconGroup;
use crate::pe::Pe;
use crate::version::VersionInfo;

pub const RT_ICON: u32 = 3;
pub const RT_RCDATA: u32 = 10;
pub const RT_GROUP_ICON: u32 = 14;
pub const RT_VERSION: u32 = 16;

const DIRECTORY_HEADER: usize = 16;
const ENTRY_SIZE: usize = 8;
const DATA_ENTRY_SIZE: usize = 16;
const HIGH_BIT: u32 = 0x8000_0000;
const OFFSET_MASK: u32 = 0x7fff_ffff;
const ENTRY_BUDGET: usize = 1 << 20;
const MAX_RESOURCES: usize = 1 << 16;
const ENGLISH_US: u16 = 0x0409;

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum ResourceName {
    Id(u32),
    Text(String),
}

impl ResourceName {
    #[must_use]
    pub fn id(&self) -> Option<u32> {
        match self {
            ResourceName::Id(id) => Some(*id),
            ResourceName::Text(_) => None,
        }
    }

    #[must_use]
    pub fn text(&self) -> Option<&str> {
        match self {
            ResourceName::Id(_) => None,
            ResourceName::Text(text) => Some(text),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Resource<'a> {
    pub kind: ResourceName,
    pub name: ResourceName,
    pub language: u16,
    pub code_page: u32,
    pub data: &'a [u8],
}

#[derive(Clone, Debug, Default)]
pub struct Resources<'a> {
    items: Vec<Resource<'a>>,
}

impl<'a> Resources<'a> {
    pub(crate) fn walk(pe: &Pe<'a>, base: &'a [u8]) -> Result<Resources<'a>> {
        let mut walker = Walker {
            pe,
            base,
            budget: ENTRY_BUDGET,
            items: Vec::new(),
        };
        for kind in walker.entries(0)? {
            let Target::Directory(kind_directory) = kind.target else {
                continue;
            };
            for name in walker.entries(kind_directory)? {
                let Target::Directory(name_directory) = name.target else {
                    continue;
                };
                for language in walker.entries(name_directory)? {
                    let Target::Data(data_entry) = language.target else {
                        continue;
                    };
                    walker.push(&kind.key, &name.key, &language.key, data_entry)?;
                }
            }
        }
        Ok(Resources {
            items: walker.items,
        })
    }

    #[must_use]
    pub fn items(&self) -> &[Resource<'a>] {
        &self.items
    }

    pub fn of_kind(&self, kind: u32) -> impl Iterator<Item = &Resource<'a>> {
        self.items
            .iter()
            .filter(move |resource| resource.kind.id() == Some(kind))
    }

    #[must_use]
    pub fn find(&self, kind: u32, name: &ResourceName) -> Option<&Resource<'a>> {
        self.of_kind(kind).find(|resource| &resource.name == name)
    }

    pub fn version_info(&self) -> Result<Option<VersionInfo>> {
        let versions = || self.of_kind(RT_VERSION);
        let chosen = versions()
            .find(|resource| resource.language == ENGLISH_US)
            .or_else(|| versions().next());
        chosen
            .map(|resource| VersionInfo::parse(resource.data))
            .transpose()
    }

    #[must_use]
    pub fn icon_groups(&self) -> Vec<IconGroup<'a>> {
        let mut icons: HashMap<u32, Vec<&Resource<'a>>> = HashMap::new();
        for icon in self.of_kind(RT_ICON) {
            if let Some(id) = icon.name.id() {
                icons.entry(id).or_default().push(icon);
            }
        }
        self.of_kind(RT_GROUP_ICON)
            .filter_map(|group| IconGroup::from_resource(&icons, group))
            .collect()
    }
}

#[derive(Clone, Copy)]
enum Target {
    Directory(usize),
    Data(usize),
}

struct Entry {
    key: ResourceName,
    target: Target,
}

struct Walker<'p, 'a> {
    pe: &'p Pe<'a>,
    base: &'a [u8],
    budget: usize,
    items: Vec<Resource<'a>>,
}

impl<'a> Walker<'_, 'a> {
    fn entries(&mut self, directory: usize) -> Result<Vec<Entry>> {
        let named = u16_at(self.base, directory + 12).ok_or(Error::ResourceBounds)?;
        let ids = u16_at(self.base, directory + 14).ok_or(Error::ResourceBounds)?;
        let count = usize::from(named) + usize::from(ids);
        self.budget = self.budget.checked_sub(count).ok_or(Error::ResourceCount)?;
        let table = slice_at(self.base, directory + DIRECTORY_HEADER, count * ENTRY_SIZE)
            .ok_or(Error::ResourceBounds)?;
        table
            .as_chunks::<ENTRY_SIZE>()
            .0
            .iter()
            .map(|raw| {
                let key = u32_at(raw, 0).ok_or(Error::ResourceBounds)?;
                let target = u32_at(raw, 4).ok_or(Error::ResourceBounds)?;
                Ok(Entry {
                    key: self.name(key)?,
                    target: match target & HIGH_BIT {
                        0 => Target::Data(target as usize),
                        _ => Target::Directory((target & OFFSET_MASK) as usize),
                    },
                })
            })
            .collect()
    }

    fn name(&self, raw: u32) -> Result<ResourceName> {
        if raw & HIGH_BIT == 0 {
            return Ok(ResourceName::Id(raw));
        }
        let at = (raw & OFFSET_MASK) as usize;
        let length = usize::from(u16_at(self.base, at).ok_or(Error::ResourceBounds)?);
        let text = slice_at(self.base, at + 2, length * 2).ok_or(Error::ResourceBounds)?;
        Ok(ResourceName::Text(utf16_until_nul(text)))
    }

    fn push(
        &mut self,
        kind: &ResourceName,
        name: &ResourceName,
        language: &ResourceName,
        entry: usize,
    ) -> Result<()> {
        if self.items.len() >= MAX_RESOURCES {
            return Err(Error::ResourceCount);
        }
        let raw = slice_at(self.base, entry, DATA_ENTRY_SIZE).ok_or(Error::ResourceBounds)?;
        let (Some(rva), Some(size), Some(code_page)) =
            (u32_at(raw, 0), u32_at(raw, 4), u32_at(raw, 8))
        else {
            return Err(Error::ResourceBounds);
        };
        let data = match size {
            0 => Some(&[][..]),
            size => self
                .pe
                .bytes_at(rva)
                .and_then(|bytes| bytes.get(..size as usize)),
        };
        let Some(data) = data else {
            return Ok(());
        };
        self.items.push(Resource {
            kind: kind.clone(),
            name: name.clone(),
            language: match language {
                ResourceName::Id(id) => *id as u16,
                ResourceName::Text(_) => 0,
            },
            code_page,
            data,
        });
        Ok(())
    }
}
