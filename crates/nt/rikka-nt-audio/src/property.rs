use std::sync::Arc;

use rikka_nt_abi::Plain;
use rikka_nt_com::{Guid, HResult, Interface, Outcome, encoded, status_of, this};
use rikka_nt_kernel::function_table;
use rikka_nt_kernel::subsystem::{User, Width, copy_out};

use crate::endpoint::{Direction, Endpoint};
use crate::text::task_memory;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
#[repr(C)]
pub(crate) struct Key {
    set: Guid,
    number: u32,
}

unsafe impl Plain for Key {}

const DEVICE: Guid = Guid::new("a45c254e-df1c-4efd-8020-67d146a850e0");
const INTERFACE: Guid = Guid::new("026e516e-b814-414b-83cd-856d6fef4822");
const ENGINE: Guid = Guid::new("f19f064d-082c-4e27-bc73-6882a1bb8e4c");
const ENGINE_OEM: Guid = Guid::new("e4870e26-3cc5-4cd2-ba46-ca0a9a70ed04");
const ENDPOINT: Guid = Guid::new("1da5d803-d492-4edd-8c23-e0c0ffee7f0e");
const CONTAINER: Guid = Guid::new("8c7ed206-3f8a-4827-b3ab-ae9e1faefc6c");
const INSTANCE: Guid = Guid::new("78c34fc8-104a-4aca-9ea4-524d52996e57");

const fn key(set: Guid, number: u32) -> Key {
    Key { set, number }
}

const DESCRIPTION: Key = key(DEVICE, 2);
const ENUMERATOR: Key = key(DEVICE, 24);
const FRIENDLY_NAME: Key = key(DEVICE, 14);
const INTERFACE_NAME: Key = key(INTERFACE, 2);
const DEVICE_FORMAT: Key = key(ENGINE, 0);
const OEM_FORMAT: Key = key(ENGINE_OEM, 3);
const FORM_FACTOR: Key = key(ENDPOINT, 0);
const SPEAKERS: Key = key(ENDPOINT, 3);
const ENDPOINT_GUID: Key = key(ENDPOINT, 4);
const HAS_EVENT_MODE: Key = key(ENDPOINT, 7);
const CONTAINER_ID: Key = key(CONTAINER, 2);
const INSTANCE_ID: Key = key(INSTANCE, 256);

#[derive(Clone, Debug)]
pub(crate) enum Value {
    Empty,
    Text(String),
    Number(u32),
    Bytes(Vec<u8>),
    Identifier(Guid),
}

impl Value {
    pub(crate) fn write(&self, to: u64) -> Outcome {
        const DATA_AT: usize = 8;
        const EMPTY: u16 = 0;
        const NUMBER: u16 = 19;
        const TEXT: u16 = 31;
        const BYTES: u16 = 65;
        const IDENTIFIER: u16 = 72;
        let width = Width::of_process();
        let mut data = Vec::new();
        let kind = match self {
            Self::Empty => EMPTY,
            Self::Text(text) => {
                width.append(&mut data, task_memory(&encoded(text))?);
                TEXT
            }
            Self::Number(number) => {
                data.extend(number.to_le_bytes());
                NUMBER
            }
            Self::Bytes(bytes) => {
                let len_field = if width == Width::Narrow { 4 } else { 8 };
                data.extend((bytes.len() as u32).to_le_bytes());
                data.resize(len_field, 0);
                width.append(&mut data, task_memory(bytes)?);
                BYTES
            }
            Self::Identifier(guid) => {
                width.append(&mut data, task_memory(&guid.0)?);
                IDENTIFIER
            }
        };
        let mut bytes = u64::from(kind).to_le_bytes().to_vec();
        bytes.extend(data);
        let len = DATA_AT + 2 * if width == Width::Narrow { 4 } else { 8 };
        bytes.resize(len, 0);
        copy_out(to, &bytes)?;
        Ok(HResult::OK)
    }
}

const PROPERTY_STORE: Interface = Interface {
    id: Guid::new("886d8eeb-8cf2-4446-8d02-cdba1dbdcf99"),
    extends: &[],
    methods: || {
        function_table! {
            GetCount => count,
            GetAt => key_at,
            GetValue => value,
            SetValue => set_value,
            Commit => commit,
        }
        .to_vec()
    },
};

#[derive(Debug)]
pub(crate) struct Properties(Vec<(Key, Value)>);

sound_class!(Properties: PROPERTY_STORE);

impl Properties {
    pub(crate) fn of(endpoint: &Endpoint) -> Arc<Self> {
        const LINE_LEVEL: u32 = 2;
        const SPEAKER: u32 = 1;
        const MICROPHONE: u32 = 4;
        const HEADPHONES: u32 = 3;
        let name = endpoint.title.to_lowercase();
        let form = match endpoint.direction {
            Direction::Capture if name.contains("line") => LINE_LEVEL,
            Direction::Capture => MICROPHONE,
            Direction::Render if name.contains("head") => HEADPHONES,
            Direction::Render => SPEAKER,
        };
        let detail = endpoint.detail.as_ref().unwrap_or(&endpoint.title);
        let format = endpoint.mixing.to_bytes();
        Arc::new(Self(vec![
            (FRIENDLY_NAME, Value::Text(endpoint.title.clone())),
            (DESCRIPTION, Value::Text(detail.clone())),
            (INTERFACE_NAME, Value::Text(endpoint.title.clone())),
            (ENUMERATOR, Value::Text("MMDEVAPI".to_owned())),
            (DEVICE_FORMAT, Value::Bytes(format.clone())),
            (OEM_FORMAT, Value::Bytes(format)),
            (FORM_FACTOR, Value::Number(form)),
            (SPEAKERS, Value::Number(endpoint.mixing.mask())),
            (
                ENDPOINT_GUID,
                Value::Text(format!("{{{}}}", endpoint.guid()).to_uppercase()),
            ),
            (HAS_EVENT_MODE, Value::Number(1)),
            (CONTAINER_ID, Value::Identifier(endpoint.guid())),
            (
                INSTANCE_ID,
                Value::Text(format!("SWD\\MMDEVAPI\\{}", endpoint.id())),
            ),
        ]))
    }
}

fn count(store: u64, to: User<u32>) -> u32 {
    let done = || {
        to.write(this::<Properties>(store)?.0.len() as u32)?;
        Ok(HResult::OK)
    };
    status_of(done())
}

fn key_at(store: u64, index: u32, to: User<Key>) -> u32 {
    let done = || {
        let store = this::<Properties>(store)?;
        let (key, _) = store
            .0
            .get(index as usize)
            .ok_or(HResult::INVALID_ARGUMENT)?;
        to.write(*key)?;
        Ok(HResult::OK)
    };
    status_of(done())
}

fn value(store: u64, key: User<Key>, to: u64) -> u32 {
    let done = || {
        let store = this::<Properties>(store)?;
        let wanted = key.read()?;
        let found = store.0.iter().find(|(key, _)| *key == wanted);
        if found.is_none() {
            tracing::debug!(?wanted, "unknown property of sound device");
        }
        found.map_or(&Value::Empty, |(_, value)| value).write(to)
    };
    status_of(done())
}

fn set_value(_store: u64, _key: User<Key>, _value: u64) -> u32 {
    HResult::ACCESS_DENIED.0
}

fn commit(_store: u64) -> u32 {
    HResult::OK.0
}
