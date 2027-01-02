use rikka_nt_abi::Guid;

use crate::registry::{Key, stored};
use crate::text::{from_utf16_bytes, to_utf16_bytes};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct PropertyKey {
    pub(crate) set: Guid,
    pub(crate) number: u32,
}

impl PropertyKey {
    pub(crate) const LEN: usize = 20;

    const fn new(set: Guid, number: u32) -> Self {
        Self { set, number }
    }

    pub(crate) fn bytes(self) -> [u8; Self::LEN] {
        let mut bytes = [0; Self::LEN];
        bytes[..16].copy_from_slice(&self.set.0);
        bytes[16..].copy_from_slice(&self.number.to_le_bytes());
        bytes
    }

    pub(crate) fn from_bytes(bytes: [u8; Self::LEN]) -> Self {
        let [set @ .., a, b, c, d] = bytes;
        Self::new(Guid(set), u32::from_le_bytes([a, b, c, d]))
    }

    pub(crate) const fn of_number(number: u32) -> Self {
        Self::new(DEVICE, number + 1)
    }

    pub(crate) const fn of_class_number(number: u32) -> Self {
        Self::new(CLASS_FILTERS, number + 1)
    }
}

const DEVICE: Guid = Guid::new("a45c254e-df1c-4efd-8020-67d146a850e0");
const RELATIONS: Guid = Guid::new("4340a6c5-93fa-4706-972c-7b648008a5a7");
const IDENTITY: Guid = Guid::new("78c34fc8-104a-4aca-9ea4-524d52996e57");
const CONTAINER_SET: Guid = Guid::new("8c7ed206-3f8a-4827-b3ab-ae9e1faefc6c");
const PRESENCE: Guid = Guid::new("540b947e-8b40-45bc-a8a2-6a0b894cbda2");
const TIMES: Guid = Guid::new("83da6326-97a6-4088-9453-a1923f573b29");
const DRIVER: Guid = Guid::new("a8b865dd-2e3d-4094-ad97-e593a70c75d6");
const INTERFACE: Guid = Guid::new("026e516e-b814-414b-83cd-856d6fef4822");
const INTERFACE_CLASS: Guid = Guid::new("14c83a99-0b3f-44b7-be4c-a178d3990564");
const CLASS: Guid = Guid::new("259abffc-50a7-47ce-af08-68c9a7d73366");
const CLASS_FILTERS: Guid = Guid::new("4321918b-f69e-470d-a5de-4d88c75ad24b");
const NAME_SET: Guid = Guid::new("b725f130-47ef-101a-a5f1-02608c9eebac");

pub(crate) mod key {
    use super::*;

    pub(crate) const NAME: PropertyKey = PropertyKey::new(NAME_SET, 10);
    pub(crate) const DESCRIPTION: PropertyKey = PropertyKey::new(DEVICE, 2);
    pub(crate) const HARDWARE_IDS: PropertyKey = PropertyKey::new(DEVICE, 3);
    pub(crate) const COMPATIBLE_IDS: PropertyKey = PropertyKey::new(DEVICE, 4);
    pub(crate) const SERVICE: PropertyKey = PropertyKey::new(DEVICE, 6);
    pub(crate) const CLASS_LABEL: PropertyKey = PropertyKey::new(DEVICE, 9);
    pub(crate) const CLASS_ID: PropertyKey = PropertyKey::new(DEVICE, 10);
    pub(crate) const DRIVER_KEY: PropertyKey = PropertyKey::new(DEVICE, 11);
    pub(crate) const CONFIGURATION_FLAGS: PropertyKey = PropertyKey::new(DEVICE, 12);
    pub(crate) const MANUFACTURER: PropertyKey = PropertyKey::new(DEVICE, 13);
    pub(crate) const FRIENDLY_NAME: PropertyKey = PropertyKey::new(DEVICE, 14);
    pub(crate) const LOCATION: PropertyKey = PropertyKey::new(DEVICE, 15);
    pub(crate) const CAPABILITIES: PropertyKey = PropertyKey::new(DEVICE, 17);
    pub(crate) const UPPER_FILTERS: PropertyKey = PropertyKey::new(DEVICE, 19);
    pub(crate) const LOWER_FILTERS: PropertyKey = PropertyKey::new(DEVICE, 20);
    pub(crate) const BUS_TYPE: PropertyKey = PropertyKey::new(DEVICE, 21);
    pub(crate) const LEGACY_BUS_TYPE: PropertyKey = PropertyKey::new(DEVICE, 22);
    pub(crate) const BUS_NUMBER: PropertyKey = PropertyKey::new(DEVICE, 23);
    pub(crate) const ENUMERATOR: PropertyKey = PropertyKey::new(DEVICE, 24);
    pub(crate) const ADDRESS: PropertyKey = PropertyKey::new(DEVICE, 30);
    pub(crate) const INSTALL_STATE: PropertyKey = PropertyKey::new(DEVICE, 36);
    pub(crate) const LOCATION_PATHS: PropertyKey = PropertyKey::new(DEVICE, 37);
    pub(crate) const BASE_CONTAINER: PropertyKey = PropertyKey::new(DEVICE, 38);
    pub(crate) const INSTANCE: PropertyKey = PropertyKey::new(IDENTITY, 256);
    pub(crate) const STATUS: PropertyKey = PropertyKey::new(RELATIONS, 2);
    pub(crate) const PROBLEM: PropertyKey = PropertyKey::new(RELATIONS, 3);
    pub(crate) const PARENT: PropertyKey = PropertyKey::new(RELATIONS, 8);
    pub(crate) const CHILDREN: PropertyKey = PropertyKey::new(RELATIONS, 9);
    pub(crate) const SIBLINGS: PropertyKey = PropertyKey::new(RELATIONS, 10);
    pub(crate) const CONTAINER: PropertyKey = PropertyKey::new(CONTAINER_SET, 2);
    pub(crate) const IS_PART_OF_MACHINE: PropertyKey = PropertyKey::new(CONTAINER_SET, 4);
    pub(crate) const NAME_BY_BUS: PropertyKey = PropertyKey::new(PRESENCE, 4);
    pub(crate) const IS_PRESENT: PropertyKey = PropertyKey::new(PRESENCE, 5);
    pub(crate) const HAS_PROBLEM: PropertyKey = PropertyKey::new(PRESENCE, 6);
    pub(crate) const INSTALLED: PropertyKey = PropertyKey::new(TIMES, 100);
    pub(crate) const FIRST_INSTALLED: PropertyKey = PropertyKey::new(TIMES, 101);
    pub(crate) const ARRIVED: PropertyKey = PropertyKey::new(TIMES, 102);
    pub(crate) const DRIVER_DATE: PropertyKey = PropertyKey::new(DRIVER, 2);
    pub(crate) const DRIVER_VERSION: PropertyKey = PropertyKey::new(DRIVER, 3);
    pub(crate) const DRIVER_DESCRIPTION: PropertyKey = PropertyKey::new(DRIVER, 4);
    pub(crate) const DRIVER_FILE: PropertyKey = PropertyKey::new(DRIVER, 5);
    pub(crate) const MATCHING_ID: PropertyKey = PropertyKey::new(DRIVER, 8);
    pub(crate) const DRIVER_PROVIDER: PropertyKey = PropertyKey::new(DRIVER, 9);
    pub(crate) const INTERFACE_IS_ENABLED: PropertyKey = PropertyKey::new(INTERFACE, 3);
    pub(crate) const INTERFACE_CLASS_ID: PropertyKey = PropertyKey::new(INTERFACE, 4);
    pub(crate) const DEFAULT_INTERFACE: PropertyKey = PropertyKey::new(super::INTERFACE_CLASS, 2);
    pub(crate) const CLASS_NAME: PropertyKey = PropertyKey::new(super::CLASS, 2);
    pub(crate) const CLASS_SHORT_NAME: PropertyKey = PropertyKey::new(super::CLASS, 3);
    pub(crate) const CLASS_ICON: PropertyKey = PropertyKey::new(super::CLASS, 4);
}

pub(crate) mod kind {
    pub(crate) const EMPTY: u32 = 0;
    pub(crate) const NUMBER: u32 = 7;
    pub(crate) const ID: u32 = 0xd;
    pub(crate) const TIME: u32 = 0x10;
    pub(crate) const FLAG: u32 = 0x11;
    pub(crate) const TEXT: u32 = 0x12;
    pub(crate) const BYTES: u32 = 0x1003;
    pub(crate) const TEXTS: u32 = 0x2012;
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Value {
    Text(String),
    Texts(Vec<String>),
    Id(Guid),
    Number(u32),
    Flag(bool),
    Time(u64),
    Raw(u32, Vec<u8>),
}

impl Value {
    pub(crate) fn text(text: impl Into<String>) -> Self {
        Self::Text(text.into())
    }

    pub(crate) fn texts<T: Into<String>>(texts: impl IntoIterator<Item = T>) -> Self {
        Self::Texts(texts.into_iter().map(Into::into).collect())
    }

    pub(crate) fn given(kind: u32, bytes: Vec<u8>) -> Self {
        let text = || from_utf16_bytes(&bytes).ok();
        let known = match kind {
            kind::TEXT => text().map(|text| Self::text(text.trim_end_matches('\0'))),
            kind::TEXTS => text().map(|text| {
                let texts = text.split('\0').filter(|text| !text.is_empty());
                Self::texts(texts)
            }),
            kind::NUMBER => {
                let number = bytes.first_chunk();
                number.map(|number| Self::Number(u32::from_le_bytes(*number)))
            }
            kind::ID => bytes
                .as_slice()
                .try_into()
                .ok()
                .map(|id| Self::Id(Guid(id))),
            _ => None,
        };
        known.unwrap_or(Self::Raw(kind, bytes))
    }

    fn told_by_registry(kind: u32, data: Vec<u8>) -> Option<Self> {
        if kind != kind::ID {
            return Some(Self::given(kind, data));
        }
        let text = from_utf16_bytes(&data).ok()?;
        Guid::parse(text.trim_end_matches('\0')).map(Self::Id)
    }

    pub(crate) fn kind(&self) -> u32 {
        match self {
            Self::Text(_) => kind::TEXT,
            Self::Texts(_) => kind::TEXTS,
            Self::Id(_) => kind::ID,
            Self::Number(_) => kind::NUMBER,
            Self::Flag(_) => kind::FLAG,
            Self::Time(_) => kind::TIME,
            Self::Raw(kind, _) => *kind,
        }
    }

    pub(crate) fn bytes(&self) -> Vec<u8> {
        const YES: u8 = u8::MAX;
        match self {
            Self::Text(text) => to_utf16_bytes(&format!("{text}\0")),
            Self::Texts(texts) => {
                let joined: String = texts.iter().map(|text| format!("{text}\0")).collect();
                to_utf16_bytes(&format!("{joined}\0"))
            }
            Self::Id(id) => id.0.to_vec(),
            Self::Number(number) => number.to_le_bytes().to_vec(),
            Self::Flag(is_set) => vec![if *is_set { YES } else { 0 }],
            Self::Time(ticks) => ticks.to_le_bytes().to_vec(),
            Self::Raw(_, bytes) => bytes.clone(),
        }
    }

    pub(crate) fn in_registry(&self) -> (u32, Vec<u8>) {
        let kind = match self {
            Self::Text(_) | Self::Raw(kind::TEXT, _) => stored::TEXT,
            Self::Texts(_) | Self::Raw(kind::TEXTS, _) => stored::TEXTS,
            Self::Id(id) => return (stored::TEXT, Self::text(id.braced().to_string()).bytes()),
            Self::Number(_) | Self::Raw(kind::NUMBER, _) => stored::NUMBER,
            Self::Flag(is_set) => {
                let number = u32::from(*is_set).to_le_bytes();
                return (stored::NUMBER, number.to_vec());
            }
            Self::Time(_) | Self::Raw(..) => stored::BYTES,
        };
        (kind, self.bytes())
    }
}

pub(crate) type PropertyChange = (PropertyKey, Option<Value>);

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct Properties(Vec<(PropertyKey, Value)>);

const IN_REGISTRY: [(PropertyKey, &str, u32); 16] = [
    (key::DESCRIPTION, "DeviceDesc", kind::TEXT),
    (key::HARDWARE_IDS, "HardwareID", kind::TEXTS),
    (key::COMPATIBLE_IDS, "CompatibleIDs", kind::TEXTS),
    (key::SERVICE, "Service", kind::TEXT),
    (key::CLASS_ID, "ClassGUID", kind::ID),
    (key::DRIVER_KEY, "Driver", kind::TEXT),
    (key::CONFIGURATION_FLAGS, "ConfigFlags", kind::NUMBER),
    (key::MANUFACTURER, "Mfg", kind::TEXT),
    (key::FRIENDLY_NAME, "FriendlyName", kind::TEXT),
    (key::LOCATION, "LocationInformation", kind::TEXT),
    (key::CAPABILITIES, "Capabilities", kind::NUMBER),
    (key::ADDRESS, "Address", kind::NUMBER),
    (key::BASE_CONTAINER, "ContainerID", kind::ID),
    (key::CLASS_LABEL, "Class", kind::TEXT),
    (key::UPPER_FILTERS, "UpperFilters", kind::TEXTS),
    (key::LOWER_FILTERS, "LowerFilters", kind::TEXTS),
];

impl Properties {
    pub(crate) fn read_from(registry: &Key) -> Self {
        let mut properties = Self::default();
        for (property, name, kind) in IN_REGISTRY {
            let known = registry.value(name);
            let value = known.and_then(|known| Value::told_by_registry(kind, known.data));
            if let Some(value) = value {
                properties.set(property, value);
            }
        }
        properties
    }

    pub(super) fn write_to(&self, registry: &Key) {
        for (property, name, _) in IN_REGISTRY {
            if let Some(value) = self.get(property) {
                let (kind, data) = value.in_registry();
                registry.set_value(name.to_owned(), kind, data);
            }
        }
    }

    pub(crate) fn with(mut self, key: PropertyKey, value: Value) -> Self {
        self.set(key, value);
        self
    }

    pub(crate) fn set(&mut self, key: PropertyKey, value: Value) {
        match self.0.iter_mut().find(|(known, _)| *known == key) {
            Some((_, known)) => *known = value,
            None => self.0.push((key, value)),
        }
    }

    pub(crate) fn remove(&mut self, key: PropertyKey) {
        self.0.retain(|(known, _)| *known != key);
    }

    pub(crate) fn apply(&mut self, changes: Vec<PropertyChange>) {
        for (key, value) in changes {
            match value {
                Some(value) => self.set(key, value),
                None => self.remove(key),
            }
        }
    }

    pub(crate) fn get(&self, key: PropertyKey) -> Option<&Value> {
        let found = self.0.iter().find(|(known, _)| *known == key);
        found.map(|(_, value)| value)
    }

    pub(crate) fn text(&self, key: PropertyKey) -> Option<&str> {
        match self.get(key)? {
            Value::Text(text) => Some(text),
            _ => None,
        }
    }

    pub(crate) fn iter(&self) -> impl Iterator<Item = &(PropertyKey, Value)> {
        self.0.iter()
    }
}
