use std::sync::Arc;

use rikka_nt_abi::{Guid, NtStatus};

use super::matches;
use crate::hardware::{PropertyKey, Value, kind};
use crate::registry::{Key, stored};
use crate::session::Session;
use crate::text::to_utf16_bytes;

const NODES: [(&str, &str); 2] = [
    ("SYSTEM", "\\REGISTRY\\MACHINE\\SYSTEM\\DriverDatabase"),
    ("DRIVERS", "\\REGISTRY\\MACHINE\\DRIVERS\\DriverDatabase"),
];
const USUAL_NODE: usize = 1;

const NODE: PropertyKey = PropertyKey {
    set: Guid::new("0d6c5bd7-ad27-498d-89ff-da372b38f7af"),
    number: 2,
};

const DRIVER_INFS: PropertyKey = PropertyKey {
    set: Guid::new(DEVICE_IDS),
    number: 2,
};
const DRIVER_MATCHES: PropertyKey = PropertyKey {
    set: Guid::new(DEVICE_IDS),
    number: 3,
};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u32)]
pub(super) enum Shelf {
    Database = 0x1_0001,
    Packages = 0x1_0002,
    Infs = 0x1_0003,
    Files = 0x1_0004,
    Ids = 0x1_0005,
}

#[derive(Clone, Copy)]
enum Stored {
    Alone(&'static str, u32),
    InVersion(usize, usize),
}

struct Entry {
    number: u32,
    kind: u32,
    stored: Stored,
}

const SHORT_NUMBER: u32 = 5;
const LONG_NUMBER: u32 = 9;
const STATUS: u32 = 0x18;
const IDS: u32 = 0x100d;

const STORED_PROPERTY: u32 = 0xffff_0000;

const fn alone(number: u32, kind: u32, name: &'static str, stored: u32) -> Entry {
    Entry {
        number,
        kind,
        stored: Stored::Alone(name, stored),
    }
}

const fn in_version(number: u32, kind: u32, at: usize, len: usize) -> Entry {
    Entry {
        number,
        kind,
        stored: Stored::InVersion(at, len),
    }
}

const DATABASE: &[Entry] = &[
    alone(2, kind::NUMBER, "Version", stored::NUMBER),
    alone(3, SHORT_NUMBER, "Architecture", stored::NUMBER),
    alone(4, kind::BYTES, "OemInfMap", stored::BYTES),
    alone(8, kind::FLAG, "Updated", stored::NUMBER),
    alone(9, kind::NUMBER, "UnloadTimeout", stored::NUMBER),
    alone(10, kind::NUMBER, "ConfigMode", stored::NUMBER),
    alone(16, kind::NUMBER, "ConfigOptions", stored::NUMBER),
    alone(17, kind::NUMBER, "SchemaVersion", stored::NUMBER),
    alone(18, kind::TIME, "UpdateDate", stored::BYTES),
    alone(19, kind::NUMBER, "SetupOptions", stored::NUMBER),
    alone(20, STATUS, "SetupStatus", stored::NUMBER),
    alone(21, kind::TEXT, "SystemRoot", stored::TEXT),
];

const PACKAGES: &[Entry] = &[
    alone(2, kind::TEXT, "", stored::TEXT),
    alone(3, kind::TEXT, "InfName", stored::TEXT),
    alone(4, kind::TEXT, "OemPath", stored::TEXT),
    in_version(5, kind::FLAG, 0, 1),
    in_version(6, kind::FLAG, 1, 1),
    alone(7, kind::TEXT, "SignerName", stored::TEXT),
    alone(8, kind::NUMBER, "SignerScore", stored::NUMBER),
    alone(9, kind::FLAG, "F6", stored::NUMBER),
    in_version(10, SHORT_NUMBER, 2, 2),
    in_version(11, kind::NUMBER, 4, 4),
    alone(12, kind::TEXT, "Provider", stored::TEXT),
    in_version(13, kind::ID, 8, 16),
    in_version(14, kind::TIME, 0x18, 8),
    in_version(15, LONG_NUMBER, 0x20, 8),
    alone(16, kind::FLAG, "BootCritical", stored::NUMBER),
    in_version(17, kind::NUMBER, 0x28, 4),
    alone(19, kind::FLAG, "Configurable", stored::NUMBER),
    alone(20, kind::ID, "ExtensionId", stored::BYTES),
    alone(21, kind::NUMBER, "StatusFlags", stored::NUMBER),
    alone(22, kind::NUMBER, "LockLevel", stored::NUMBER),
    alone(23, kind::TEXT, "Product", stored::TEXT),
    alone(24, kind::TEXTS, "TargetComputerIds", stored::TEXTS),
    alone(25, kind::FLAG, "SystemCritical", stored::NUMBER),
    alone(26, kind::TIME, "ImportDate", stored::BYTES),
    alone(27, kind::NUMBER, "ClassVersion", stored::NUMBER),
    alone(28, kind::FLAG, "NeedsReconfig", stored::NUMBER),
    alone(34, IDS, "ExtensionContractIds", stored::BYTES),
    alone(35, LONG_NUMBER, "FileSize", stored::LONG_NUMBER),
    alone(36, LONG_NUMBER, "DiskSize", stored::LONG_NUMBER),
    alone(37, kind::TEXT, "Catalog", stored::TEXT),
    alone(39, kind::NUMBER, "PrimitiveFlags", stored::NUMBER),
    alone(41, kind::FLAG, "Invalidated", stored::NUMBER),
    alone(43, kind::NUMBER, "OsVersionFloor", stored::NUMBER),
    alone(44, kind::NUMBER, "OsVersionCeiling", stored::NUMBER),
    alone(45, kind::NUMBER, "IsolationFlags", stored::NUMBER),
    alone(47, kind::FLAG, "Isolated", stored::NUMBER),
    alone(48, LONG_NUMBER, "ManifestHash", stored::LONG_NUMBER),
    alone(50, kind::NUMBER, "CatalogAttributes", stored::NUMBER),
];

const INFS: &[Entry] = &[
    alone(2, kind::TEXTS, "", stored::TEXTS),
    alone(3, kind::TEXT, "Active", stored::TEXT),
    alone(4, kind::TEXTS, "Configurations", stored::TEXTS),
    alone(5, kind::FLAG, "Locked", stored::NUMBER),
];

const FILES: &[Entry] = &[
    alone(2, kind::TEXT, "", stored::TEXT),
    alone(3, kind::TEXT, "SubDir", stored::TEXT),
];

const DEVICE_IDS: &str = "8163eb04-142c-4f7a-94e1-a274cc47dbba";

impl Shelf {
    pub(super) fn of(kind: u32) -> Option<Self> {
        [
            Self::Database,
            Self::Packages,
            Self::Infs,
            Self::Files,
            Self::Ids,
        ]
        .into_iter()
        .find(|shelf| *shelf as u32 == kind)
    }

    fn folder(self) -> &'static str {
        match self {
            Self::Database => "",
            Self::Packages => "\\DriverPackages",
            Self::Infs => "\\DriverInfFiles",
            Self::Files => "\\DriverFiles",
            Self::Ids => "\\DeviceIds",
        }
    }

    fn own(self) -> (Guid, &'static [Entry]) {
        let (set, entries) = match self {
            Self::Database => ("8163eb00-142c-4f7a-94e1-a274cc47dbba", DATABASE),
            Self::Packages => ("8163eb01-142c-4f7a-94e1-a274cc47dbba", PACKAGES),
            Self::Infs => ("8163eb02-142c-4f7a-94e1-a274cc47dbba", INFS),
            Self::Files => ("8163eb03-142c-4f7a-94e1-a274cc47dbba", FILES),
            Self::Ids => (DEVICE_IDS, &[][..]),
        };
        (Guid::new(set), entries)
    }

    fn entry(self, key: PropertyKey) -> Option<&'static Entry> {
        let (set, entries) = self.own();
        let mut entries = entries.iter().filter(|_| set == key.set);
        entries.find(|entry| entry.number == key.number)
    }

    fn paths(self, name: &str) -> Result<Vec<String>, NtStatus> {
        let (node, name) = match name.strip_prefix('@') {
            Some(rest) => {
                let (node, name) = rest.split_once(':').unwrap_or((rest, ""));
                (Some(node), name)
            }
            None => (None, name),
        };
        let node = if self == Self::Database && node.is_none() && !name.is_empty() {
            Some(name)
        } else {
            node
        };
        let known = NODES
            .iter()
            .filter(|(known, _)| node.is_none_or(|node| known.eq_ignore_ascii_case(node)));
        let paths: Vec<String> = known
            .map(|(_, root)| match self {
                Self::Database => (*root).to_owned(),
                _ => format!("{root}{}\\{}", self.folder(), name.replace('\\', "#")),
            })
            .collect();
        if paths.is_empty() {
            return Err(NtStatus::OBJECT_NAME_NOT_FOUND);
        }
        Ok(paths)
    }

    pub(super) fn names(self) -> Vec<String> {
        let registry = &Session::current().registry;
        let mut names = Vec::new();
        for (node, root) in NODES {
            let Ok(shelf) = registry.open(None, &format!("{root}{}", self.folder())) else {
                continue;
            };
            if self == Self::Database {
                names.push(node.to_owned());
            } else if let Ok(found) = shelf.subkey_names() {
                names.extend(found.iter().cloned());
            }
        }
        names
    }

    fn opened(self, name: &str) -> Result<Vec<Arc<Key>>, NtStatus> {
        let registry = &Session::current().registry;
        let paths = self.paths(name)?;
        let found = paths
            .iter()
            .filter_map(|path| registry.open(None, path).ok());
        Ok(found.collect())
    }

    pub(super) fn open(self, name: &str) -> Result<Arc<Key>, NtStatus> {
        let found = self.opened(name)?.into_iter().next();
        found.ok_or(NtStatus::OBJECT_NAME_NOT_FOUND)
    }

    fn matched(self, name: &str, find: fn(&Key) -> Vec<String>) -> Result<Vec<u8>, NtStatus> {
        let found: Vec<String> = self.opened(name)?.iter().flat_map(|id| find(id)).collect();
        if found.is_empty() {
            return Err(NtStatus::NOT_FOUND);
        }
        Ok(Value::Texts(found).bytes())
    }

    pub(super) fn ensure(self, name: &str) -> Result<Arc<Key>, NtStatus> {
        if let Ok(known) = self.open(name) {
            return Ok(known);
        }
        let paths = self.paths(name)?;
        let path = paths.get(USUAL_NODE).or(paths.first());
        let path = path.ok_or(NtStatus::OBJECT_NAME_NOT_FOUND)?;
        create(path)
    }

    pub(super) fn delete(self, name: &str) -> Result<(), NtStatus> {
        let key = self.open(name)?;
        Session::current().registry.delete_tree(&key)
    }

    pub(super) fn property(self, name: &str, key: PropertyKey) -> Result<(u32, Vec<u8>), NtStatus> {
        let object = self.open(name)?;
        if key == NODE {
            let node = NODES.iter().find(|(_, root)| object.path.starts_with(root));
            let node = node.map_or("", |(node, _)| node);
            return Ok((kind::TEXT, to_utf16_bytes(&format!("{node}\0"))));
        }
        if key == DRIVER_INFS {
            return Ok((kind::TEXTS, self.matched(name, matches::infs)?));
        }
        if key == DRIVER_MATCHES {
            return Ok((kind::TEXTS, self.matched(name, matches::all)?));
        }
        let Some(entry) = self.entry(key) else {
            tracing::debug!(?self, name, ?key, "unusual property of driver wanted");
            let apart = object.subkey(&place_apart(key))?;
            let value = apart.and_then(|apart| apart.value(""));
            return value
                .map(|value| (value.kind & !STORED_PROPERTY, value.data))
                .ok_or(NtStatus::NOT_FOUND);
        };
        entry
            .read(&object)
            .map(|bytes| (entry.kind, bytes))
            .ok_or(NtStatus::NOT_FOUND)
    }

    pub(super) fn set_property(
        self,
        name: &str,
        key: PropertyKey,
        kind: u32,
        bytes: Vec<u8>,
    ) -> Result<(), NtStatus> {
        let object = self.open(name)?;
        if key == DRIVER_MATCHES {
            let Value::Texts(texts) = Value::given(kind::TEXTS, bytes) else {
                return Err(NtStatus::INVALID_PARAMETER);
            };
            return matches::replace(&Session::current().registry, &object, &texts);
        }
        let Some(entry) = self.entry(key) else {
            let path = format!("{}\\{}", object.path, place_apart(key));
            let registry = &Session::current().registry;
            let apart = create(&path)?;
            return registry.set_value(&apart, String::new(), kind | STORED_PROPERTY, bytes);
        };
        entry.write(&object, bytes)
    }

    pub(super) fn property_keys(self, name: &str) -> Result<Vec<PropertyKey>, NtStatus> {
        let object = self.open(name)?;
        let (set, entries) = self.own();
        let there = entries
            .iter()
            .filter(|entry| entry.read(&object).is_some())
            .map(|entry| PropertyKey {
                set,
                number: entry.number,
            });
        let mut there: Vec<PropertyKey> = there.collect();
        if self == Self::Ids && self.matched(name, matches::infs).is_ok() {
            there.extend([DRIVER_INFS, DRIVER_MATCHES]);
        }
        Ok(there)
    }
}

fn create(path: &str) -> Result<Arc<Key>, NtStatus> {
    let registry = &Session::current().registry;
    let ends = path.match_indices('\\').skip(1).map(|(end, _)| end);
    for end in ends {
        registry.create(None, &path[..end], false, "")?;
    }
    registry.create(None, path, false, "").map(|(key, _)| key)
}

fn place_apart(key: PropertyKey) -> String {
    format!("Properties\\{}\\{:04X}", key.set.braced(), key.number)
}

const VERSION: &str = "Version";
const VERSION_LEN: usize = 0x30;

impl Entry {
    fn read(&self, object: &Key) -> Option<Vec<u8>> {
        const YES: u8 = u8::MAX;
        let bytes = match self.stored {
            Stored::Alone(name, _) => object.value(name)?.data,
            Stored::InVersion(at, len) => {
                let version = object.value(VERSION)?.data;
                version.get(at..at + len)?.to_vec()
            }
        };
        Some(match self.kind {
            kind::FLAG => vec![if bytes.iter().any(|byte| *byte != 0) {
                YES
            } else {
                0
            }],
            SHORT_NUMBER => bytes.get(..size_of::<u16>())?.to_vec(),
            _ => bytes,
        })
    }

    fn write(&self, object: &Key, bytes: Vec<u8>) -> Result<(), NtStatus> {
        let registry = &Session::current().registry;
        match self.stored {
            Stored::Alone(name, _) if bytes.is_empty() => {
                registry.delete_value(object, name.to_owned())
            }
            Stored::Alone(name, stored) => {
                let data = match self.kind {
                    kind::FLAG => u32::from(bytes[0] != 0).to_le_bytes().to_vec(),
                    SHORT_NUMBER => {
                        let mut bytes = bytes;
                        bytes.resize(size_of::<u32>(), 0);
                        bytes
                    }
                    _ => bytes,
                };
                registry.set_value(object, name.to_owned(), stored, data)
            }
            Stored::InVersion(at, len) => {
                let version = object.value(VERSION).map(|version| version.data);
                let mut version = version.unwrap_or_default();
                version.resize(VERSION_LEN, 0);
                let given = match self.kind {
                    kind::FLAG => vec![u8::from(bytes.first().is_some_and(|flag| *flag != 0))],
                    _ => bytes,
                };
                let given = given.into_iter().chain(std::iter::repeat(0));
                for (to, byte) in version[at..at + len].iter_mut().zip(given) {
                    *to = byte;
                }
                registry.set_value(object, VERSION.to_owned(), stored::BYTES, version)
            }
        }
    }
}
