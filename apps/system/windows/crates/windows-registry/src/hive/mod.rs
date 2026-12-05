mod parse;
mod render;

use std::cmp::Ordering;
use std::path::Path;

use jiff::Timestamp;

use crate::error::{Error, Result};
use crate::fold;
use crate::import::{Imported, RegFile};
use crate::key::owned_components;
use crate::route::{self, Mounts};
use crate::value::{Value, ValueType, to_units};

const LINK_VALUE: &str = "SymbolicLinkValue";

const NEW_SECTION_LEADING: &[u8] = b"\n";

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Arch {
    Win32,
    Win64,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct NamedValue {
    pub name: String,
    pub value: Value,
}

#[derive(Clone, Debug)]
pub struct Hive {
    preamble: Vec<u8>,
    base: Option<Vec<String>>,
    arch: Option<Arch>,
    sections: Vec<Section>,
    edit_time: Option<Timestamp>,
    modified: bool,
}

#[derive(Clone, Debug)]
struct Section {
    leading: Vec<u8>,
    path: Vec<String>,
    header: Header,
    items: Vec<Item>,
}

#[derive(Clone, Debug)]
struct Header {
    seconds: Option<u32>,
    raw: Option<Vec<u8>>,
}

#[derive(Clone, Debug)]
struct Item {
    raw: Option<Vec<u8>>,
    kind: ItemKind,
}

#[derive(Clone, Debug)]
enum ItemKind {
    Value {
        name: String,
        kind: ValueType,
        data: Vec<u8>,
    },
    Time(u64),
    Link,
    Option,
    Text,
}

impl Hive {
    pub fn parse(bytes: &[u8]) -> Result<Hive> {
        parse::parse(bytes)
    }

    pub fn load(path: impl AsRef<Path>) -> Result<Hive> {
        let path = path.as_ref();
        let bytes = std::fs::read(path).map_err(|source| Error::Read {
            path: path.to_path_buf(),
            source,
        })?;
        Hive::parse(&bytes)
    }

    pub fn save(&mut self, path: impl AsRef<Path>) -> Result<()> {
        let path = path.as_ref();
        rikka_fs::replace(path, self.to_bytes()).map_err(|source| Error::Write {
            path: path.to_path_buf(),
            source,
        })?;
        self.modified = false;
        Ok(())
    }

    #[must_use]
    pub fn to_bytes(&self) -> Vec<u8> {
        let mut out = self.preamble.clone();
        for section in &self.sections {
            out.extend_from_slice(&section.leading);
            match &section.header.raw {
                Some(raw) => out.extend_from_slice(raw),
                None => generated(&mut out, |text| {
                    render::header(
                        &section.path,
                        section.header.seconds.unwrap_or_default(),
                        text,
                    )
                }),
            }
            for item in &section.items {
                match (&item.raw, &item.kind) {
                    (Some(raw), _) => out.extend_from_slice(raw),
                    (None, ItemKind::Value { name, kind, data }) => {
                        generated(&mut out, |text| render::value(name, *kind, data, text));
                    }
                    (None, ItemKind::Time(time)) => {
                        generated(&mut out, |text| render::time(*time, text))
                    }
                    (None, ItemKind::Link) => generated(&mut out, |text| {
                        text.push_str("#link\n");
                        Ok(())
                    }),
                    (None, ItemKind::Option | ItemKind::Text) => {}
                }
            }
        }
        out
    }

    #[must_use]
    pub fn base(&self) -> Option<String> {
        self.base.as_ref().map(|base| base.join("\\"))
    }

    #[must_use]
    pub fn arch(&self) -> Option<Arch> {
        self.arch
    }

    #[must_use]
    pub fn is_modified(&self) -> bool {
        self.modified
    }

    pub fn set_edit_time(&mut self, time: Timestamp) {
        self.edit_time = Some(time);
    }

    #[must_use]
    pub fn contains_key(&self, key: &str) -> bool {
        self.contains_key_at(&owned_components(key))
    }

    #[must_use]
    pub fn subkeys(&self, key: &str) -> Vec<String> {
        self.subkeys_at(&owned_components(key))
    }

    #[must_use]
    pub fn values(&self, key: &str) -> Vec<NamedValue> {
        self.values_at(&owned_components(key))
    }

    #[must_use]
    pub fn value(&self, key: &str, name: &str) -> Option<Value> {
        self.value_at(&owned_components(key), name)
    }

    #[must_use]
    pub fn is_link(&self, key: &str) -> bool {
        self.is_link_at(&owned_components(key))
    }

    pub fn set_value(&mut self, key: &str, name: &str, value: impl Into<Value>) {
        self.set_value_at(owned_components(key), name, &value.into());
    }

    pub fn delete_value(&mut self, key: &str, name: &str) -> bool {
        self.delete_value_at(&owned_components(key), name)
    }

    pub fn create_key(&mut self, key: &str) -> bool {
        self.create_key_at(owned_components(key))
    }

    pub fn delete_key(&mut self, key: &str) -> Result<bool> {
        let path = owned_components(key);
        if path.is_empty() {
            return Err(Error::RootDeletion(self.base().unwrap_or_default()));
        }
        Ok(self.delete_key_at(&path))
    }

    pub fn import(&mut self, file: &RegFile) -> Result<Imported> {
        let base = self.base.clone().ok_or(Error::MissingBase)?;
        Ok(route::import(&mut SingleHive { base, hive: self }, file))
    }

    pub(crate) fn contains_key_at(&self, path: &[String]) -> bool {
        path.is_empty()
            || self
                .sections
                .iter()
                .any(|section| fold::starts_with(&section.path, path))
    }

    pub(crate) fn subkeys_at(&self, path: &[String]) -> Vec<String> {
        let mut names: Vec<String> = Vec::new();
        for section in &self.sections {
            if section.path.len() > path.len() && fold::starts_with(&section.path, path) {
                let name = &section.path[path.len()];
                if !names.iter().any(|known| fold::same(known, name)) {
                    names.push(name.clone());
                }
            }
        }
        names.sort_by(|left, right| fold::compare(left, right));
        names
    }

    pub(crate) fn values_at(&self, path: &[String]) -> Vec<NamedValue> {
        let mut values: Vec<NamedValue> = Vec::new();
        for item in self
            .sections_at(path)
            .flat_map(|index| &self.sections[index].items)
        {
            if let ItemKind::Value { name, kind, data } = &item.kind {
                let value = Value::from_data(*kind, data.clone());
                match values
                    .iter_mut()
                    .find(|known| fold::same(&known.name, name))
                {
                    Some(known) => known.value = value,
                    None => values.push(NamedValue {
                        name: name.clone(),
                        value,
                    }),
                }
            }
        }
        values
    }

    pub(crate) fn value_at(&self, path: &[String], wanted: &str) -> Option<Value> {
        self.sections_at(path)
            .flat_map(|index| &self.sections[index].items)
            .filter_map(|item| match &item.kind {
                ItemKind::Value { name, kind, data } if fold::same(name, wanted) => {
                    Some(Value::from_data(*kind, data.clone()))
                }
                _ => None,
            })
            .last()
    }

    pub(crate) fn is_link_at(&self, path: &[String]) -> bool {
        self.sections_at(path).any(|index| {
            self.sections[index]
                .items
                .iter()
                .any(|item| matches!(item.kind, ItemKind::Link))
        })
    }

    pub(crate) fn link_target(&self, path: &[String]) -> Option<String> {
        if !self.is_link_at(path) {
            return None;
        }
        match self.value_at(path, LINK_VALUE)? {
            Value::Other {
                kind: ValueType::LINK,
                data,
            } => {
                let units = to_units(&data)?;
                let end = units
                    .iter()
                    .rposition(|&unit| unit != 0)
                    .map_or(0, |last| last + 1);
                String::from_utf16(&units[..end]).ok()
            }
            _ => None,
        }
    }

    pub(crate) fn set_value_at(&mut self, path: Vec<String>, name: &str, value: &Value) {
        let kind = value.kind();
        let data = value.to_data();
        let matches = self.value_items(&path, name);
        if let [(section, item)] = matches.as_slice()
            && let ItemKind::Value {
                kind: known_kind,
                data: known_data,
                ..
            } = &self.sections[*section].items[*item].kind
            && *known_kind == kind
            && *known_data == data
        {
            return;
        }
        let replacement = Item {
            raw: None,
            kind: ItemKind::Value {
                name: name.to_owned(),
                kind,
                data,
            },
        };
        match matches.split_last() {
            Some((&(section, item), earlier)) => {
                self.sections[section].items[item] = replacement;
                self.touch(section);
                for &(section, item) in earlier.iter().rev() {
                    self.sections[section].items.remove(item);
                    self.touch(section);
                }
            }
            None => {
                let existing = self.sections_at(&path).next();
                let section = match existing {
                    Some(section) => section,
                    None => self.insert_section(path),
                };
                let items = &mut self.sections[section].items;
                let position = value_position(items, name);
                items.insert(position, replacement);
                self.touch(section);
            }
        }
        self.modified = true;
    }

    pub(crate) fn delete_value_at(&mut self, path: &[String], name: &str) -> bool {
        let matches = self.value_items(path, name);
        for &(section, item) in matches.iter().rev() {
            self.sections[section].items.remove(item);
            self.touch(section);
        }
        if matches.is_empty() {
            return false;
        }
        self.modified = true;
        true
    }

    pub(crate) fn create_key_at(&mut self, path: Vec<String>) -> bool {
        if self.contains_key_at(&path) {
            return false;
        }
        self.insert_section(path);
        self.modified = true;
        true
    }

    pub(crate) fn delete_key_at(&mut self, path: &[String]) -> bool {
        if path.is_empty() || !self.contains_key_at(path) {
            return false;
        }
        self.sections
            .retain(|section| !fold::starts_with(&section.path, path));
        let parent = &path[..path.len() - 1];
        if !parent.is_empty() && !self.contains_key_at(parent) {
            self.insert_section(parent.to_vec());
        }
        self.modified = true;
        true
    }

    fn sections_at<'a>(&'a self, path: &'a [String]) -> impl Iterator<Item = usize> + 'a {
        self.sections
            .iter()
            .enumerate()
            .filter(move |(_, section)| fold::same_path(&section.path, path))
            .map(|(index, _)| index)
    }

    fn value_items(&self, path: &[String], wanted: &str) -> Vec<(usize, usize)> {
        self.sections_at(path)
            .flat_map(|section| {
                self.sections[section]
                    .items
                    .iter()
                    .enumerate()
                    .filter(|(_, item)| {
                        matches!(&item.kind, ItemKind::Value { name, .. } if fold::same(name, wanted))
                    })
                    .map(move |(item, _)| (section, item))
            })
            .collect()
    }

    fn insert_section(&mut self, path: Vec<String>) -> usize {
        let position = self
            .sections
            .iter()
            .position(|section| fold::compare_paths(&section.path, &path) == Ordering::Greater)
            .unwrap_or(self.sections.len());
        let now = render::file_time(self.edit_time.unwrap_or_else(Timestamp::now));
        self.sections.insert(
            position,
            Section {
                leading: NEW_SECTION_LEADING.to_vec(),
                path,
                header: Header {
                    seconds: Some(render::unix_seconds(now)),
                    raw: None,
                },
                items: vec![Item {
                    raw: None,
                    kind: ItemKind::Time(now),
                }],
            },
        );
        position
    }

    fn touch(&mut self, index: usize) {
        let now = render::file_time(self.edit_time.unwrap_or_else(Timestamp::now));
        let section = &mut self.sections[index];
        section.header = Header {
            seconds: Some(render::unix_seconds(now)),
            raw: None,
        };
        let time = Item {
            raw: None,
            kind: ItemKind::Time(now),
        };
        match section
            .items
            .iter_mut()
            .find(|item| matches!(item.kind, ItemKind::Time(_)))
        {
            Some(item) => *item = time,
            None => section.items.insert(0, time),
        }
    }
}

struct SingleHive<'a> {
    base: Vec<String>,
    hive: &'a mut Hive,
}

impl Mounts for SingleHive<'_> {
    fn count(&self) -> usize {
        1
    }

    fn base(&self, _: usize) -> &[String] {
        &self.base
    }

    fn hive(&self, _: usize) -> &Hive {
        self.hive
    }

    fn hive_mut(&mut self, _: usize) -> &mut Hive {
        self.hive
    }
}

fn value_position(items: &[Item], name: &str) -> usize {
    items
        .iter()
        .position(|item| {
            matches!(&item.kind, ItemKind::Value { name: known, .. } if fold::compare(known, name) == Ordering::Greater)
        })
        .or_else(|| {
            items
                .iter()
                .rposition(|item| !matches!(item.kind, ItemKind::Text))
                .map(|last| last + 1)
        })
        .unwrap_or(0)
}

fn generated(out: &mut Vec<u8>, render: impl FnOnce(&mut String) -> std::fmt::Result) {
    if out.last().is_some_and(|&last| last != b'\n') {
        out.push(b'\n');
    }
    let mut text = String::new();
    render(&mut text).expect("writing to a string cannot fail");
    out.extend_from_slice(text.as_bytes());
}
