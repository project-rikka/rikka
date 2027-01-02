use std::sync::Arc;

use rikka_nt_abi::{Guid, NtStatus};
use rikka_nt_shared::Mutex;

use super::ndr::Reader;
use super::queries::property;
use crate::devices::{Control, Device};
use crate::hardware::{self, Interface, Properties, PropertyChange, ROOT, Stage, Value, key};
use crate::io::{Progress, Request};
use crate::session::Session;
use crate::text::{from_utf16_bytes, to_utf16_bytes};

mod call {
    pub(super) const CREATE: u32 = 0x0047_0400;
    pub(super) const SET_PROPERTIES: u32 = 0x0047_0404;
    pub(super) const REGISTER_INTERFACE: u32 = 0x0047_0408;
    pub(super) const SWITCH_INTERFACE: u32 = 0x0047_040c;
    pub(super) const SET_INTERFACE_PROPERTIES: u32 = 0x0047_0410;
    pub(super) const SET_LIFETIME: u32 = 0x0047_0414;
    pub(super) const LIFETIME: u32 = 0x0047_0418;
    pub(super) const SET_ATTRIBUTES: u32 = 0x0047_041c;
    pub(super) const ATTRIBUTES: u32 = 0x0047_0420;
}

mod lifetime {
    pub(super) const OF_HANDLE: u32 = 0;
    pub(super) const OF_PARENT: u32 = 1;
}

const BUS: &str = "SWD";
const UNIT_LEN: usize = 2;
const INVALID_PARAMETER: NtStatus = NtStatus::INVALID_PARAMETER;

#[derive(Debug)]
struct Made {
    id: String,
    lifetime: u32,
    attributes: u32,
    interfaces: Vec<Interface>,
}

#[derive(Debug, Default)]
pub(super) struct Software {
    made: Mutex<Option<Made>>,
}

struct Wish {
    enumerator: String,
    instance: String,
    parent: Option<String>,
    properties: Vec<PropertyChange>,
}

fn read<'a>(input: &'a [u8]) -> Result<Reader<'a>, NtStatus> {
    let mut reader = Reader::new(input)?;
    reader
        .has_target()?
        .then_some(reader)
        .ok_or(INVALID_PARAMETER)
}

fn texts(reader: &mut Reader<'_>) -> Result<Value, NtStatus> {
    let texts = from_utf16_bytes(reader.array(UNIT_LEN)?)?;
    let texts = texts.split('\0').filter(|text| !text.is_empty());
    Ok(Value::texts(texts))
}

fn properties(reader: &mut Reader<'_>) -> Result<Vec<PropertyChange>, NtStatus> {
    let count = reader.word()?;
    let mut found = Vec::new();
    for _ in 0..count {
        let (key, has_language) = property(reader)?;
        let kind = reader.word()?;
        let _len = reader.word()?;
        found.push((key, has_language, kind, reader.has_target()?));
    }
    let changes = found
        .into_iter()
        .map(|(key, has_language, kind, has_value)| {
            if has_language {
                reader.text()?;
            }
            let value = has_value.then(|| reader.array(1)).transpose()?;
            Ok((key, value.map(|bytes| Value::given(kind, bytes.to_vec()))))
        });
    changes.collect()
}

impl Wish {
    fn read(input: &[u8]) -> Result<Self, NtStatus> {
        let mut reader = read(input)?;
        let has_enumerator = reader.has_target()?;
        let has_parent = reader.has_target()?;
        let has_instance = reader.has_target()?;
        let _len = reader.word()?;
        let has_hardware_ids = reader.has_target()?;
        let _len = reader.word()?;
        let has_compatible_ids = reader.has_target()?;
        let has_container = reader.has_target()?;
        let _capabilities = reader.word()?;
        let has_description = reader.has_target()?;
        let has_location = reader.has_target()?;
        let _len = reader.word()?;
        let has_descriptor = reader.has_target()?;
        let _count = reader.word()?;
        let has_properties = reader.has_target()?;
        if !has_enumerator || !has_instance {
            return Err(INVALID_PARAMETER);
        }

        let enumerator = reader.text()?;
        let parent = has_parent.then(|| reader.text()).transpose()?;
        let instance = reader.text()?;
        let mut found = Vec::new();
        for (is_there, key) in [
            (has_hardware_ids, key::HARDWARE_IDS),
            (has_compatible_ids, key::COMPATIBLE_IDS),
        ] {
            if is_there {
                found.push((key, Some(texts(&mut reader)?)));
            }
        }
        if has_container {
            found.push((key::BASE_CONTAINER, Some(Value::Id(reader.id()?))));
        }
        for (is_there, key) in [
            (has_description, key::DESCRIPTION),
            (has_location, key::LOCATION),
        ] {
            if is_there {
                found.push((key, Some(Value::text(reader.text()?))));
            }
        }
        if has_descriptor {
            reader.array(1)?;
        }
        if has_properties {
            found.extend(properties(&mut reader)?);
        }
        Ok(Self {
            enumerator,
            instance,
            parent,
            properties: found,
        })
    }

    fn id(&self) -> Result<String, NtStatus> {
        let is_plain = |part: &str| !part.is_empty() && !part.contains(['\\', '/']);
        if !is_plain(&self.enumerator) || !is_plain(&self.instance) {
            return Err(INVALID_PARAMETER);
        }
        Ok(format!("{BUS}\\{}\\{}", self.enumerator, self.instance))
    }
}

fn terminated(text: &str, capacity: usize) -> Result<Progress, NtStatus> {
    let bytes = to_utf16_bytes(&format!("{text}\0"));
    if bytes.len() > capacity {
        return Err(NtStatus::BUFFER_TOO_SMALL);
    }
    Ok(Progress::done(bytes))
}

fn number(input: &[u8]) -> Result<u32, NtStatus> {
    let number = input.first_chunk().ok_or(INVALID_PARAMETER)?;
    Ok(u32::from_le_bytes(*number))
}

impl Software {
    fn with_made<T>(
        &self,
        act: impl FnOnce(&mut Made) -> Result<T, NtStatus>,
    ) -> Result<T, NtStatus> {
        act(self.made.lock().as_mut().ok_or(INVALID_PARAMETER)?)
    }

    fn create(&self, input: &[u8]) -> Result<String, NtStatus> {
        let wish = Wish::read(input)?;
        let id = wish.id()?;
        let hardware = &Session::current().hardware;
        let parent = {
            let tree = hardware.tree();
            let parent = wish.parent.as_deref().unwrap_or(ROOT);
            let parent = tree.device(parent).ok_or(NtStatus::NO_SUCH_DEVICE)?;
            parent.id.clone()
        };
        let mut made = self.made.lock();
        if made.is_some() {
            return Err(INVALID_PARAMETER);
        }
        let mut properties = Properties::default();
        properties.apply(wish.properties.clone());
        hardware.device_changed(&id, wish.properties);
        hardware.device_arrived(hardware::Device {
            id: id.clone(),
            parent: Some(parent),
            properties,
            interfaces: Vec::new(),
            stage: Stage::Working,
        });
        *made = Some(Made {
            id: id.clone(),
            lifetime: lifetime::OF_HANDLE,
            attributes: 0,
            interfaces: Vec::new(),
        });
        Ok(id)
    }

    fn set_properties(&self, input: &[u8]) -> Result<(), NtStatus> {
        let mut reader = read(input)?;
        let _count = reader.word()?;
        let changes = if reader.has_target()? {
            properties(&mut reader)?
        } else {
            Vec::new()
        };
        self.with_made(|made| {
            let hardware = &Session::current().hardware;
            hardware.device_changed(&made.id, changes);
            Ok(())
        })
    }

    fn register_interface(&self, input: &[u8]) -> Result<String, NtStatus> {
        let mut reader = read(input)?;
        let has_class = reader.has_target()?;
        let has_reference = reader.has_target()?;
        let _count = reader.word()?;
        let has_properties = reader.has_target()?;
        let is_enabled = reader.word()? != 0;
        let class: Guid = has_class.then(|| reader.id()).ok_or(INVALID_PARAMETER)??;
        let reference = has_reference.then(|| reader.text()).transpose()?;
        let mut interface = Interface {
            reference: reference.filter(|reference| !reference.is_empty()),
            ..Interface::plain(class)
        };
        if has_properties {
            interface.properties.apply(properties(&mut reader)?);
        }
        self.with_made(|made| {
            let path = Self::path_of(made, &interface)?;
            made.interfaces.retain(|known| !known.is(&interface));
            made.interfaces.push(interface.clone());
            if is_enabled {
                let hardware = &Session::current().hardware;
                hardware.interface_changed(&made.id, interface, true);
            }
            Ok(path)
        })
    }

    fn path_of(made: &Made, interface: &Interface) -> Result<String, NtStatus> {
        let tree = Session::current().hardware.tree();
        let device = tree.device(&made.id).ok_or(NtStatus::NO_SUCH_DEVICE)?;
        Ok(device.interface_path(interface))
    }

    fn change_interface(
        &self,
        path: &str,
        change: impl FnOnce(&str, &mut Interface) -> Result<(), NtStatus>,
    ) -> Result<(), NtStatus> {
        self.with_made(|made| {
            let mut found = None;
            for (index, interface) in made.interfaces.iter().enumerate() {
                if Self::path_of(made, interface)?.eq_ignore_ascii_case(path) {
                    found = Some(index);
                }
            }
            let index = found.ok_or(NtStatus::OBJECT_NAME_NOT_FOUND)?;
            change(&made.id, &mut made.interfaces[index])
        })
    }

    fn switch_interface(&self, input: &[u8]) -> Result<(), NtStatus> {
        let mut reader = read(input)?;
        let has_path = reader.has_target()?;
        let is_enabled = reader.word()? != 0;
        let path = has_path.then(|| reader.text()).ok_or(INVALID_PARAMETER)??;
        self.change_interface(&path, |id, interface| {
            let hardware = &Session::current().hardware;
            hardware.interface_changed(id, interface.clone(), is_enabled);
            Ok(())
        })
    }

    fn set_interface_properties(&self, input: &[u8]) -> Result<(), NtStatus> {
        let mut reader = read(input)?;
        let has_path = reader.has_target()?;
        let _count = reader.word()?;
        let has_properties = reader.has_target()?;
        let path = has_path.then(|| reader.text()).ok_or(INVALID_PARAMETER)??;
        self.change_interface(&path, |id, interface| {
            if has_properties {
                interface.properties.apply(properties(&mut reader)?);
            }
            let hardware = &Session::current().hardware;
            hardware.describe_interface(id, interface);
            Ok(())
        })
    }
}

impl Device for Software {
    fn control(&self, call: Control, _request: &Arc<Request>) -> Result<Progress, NtStatus> {
        let done = |()| Progress::done(Vec::new());
        let told = |number: u32| Progress::done(number.to_le_bytes().to_vec());
        let input = &call.input;
        match call.code {
            call::CREATE => terminated(&self.create(input)?, call.capacity),
            call::SET_PROPERTIES => self.set_properties(input).map(done),
            call::REGISTER_INTERFACE => terminated(&self.register_interface(input)?, call.capacity),
            call::SWITCH_INTERFACE => self.switch_interface(input).map(done),
            call::SET_INTERFACE_PROPERTIES => self.set_interface_properties(input).map(done),
            call::SET_LIFETIME => {
                let lifetime = number(input)?;
                if lifetime > lifetime::OF_PARENT {
                    return Err(INVALID_PARAMETER);
                }
                self.with_made(|made| {
                    made.lifetime = lifetime;
                    Ok(())
                })
                .map(done)
            }
            call::LIFETIME => self.with_made(|made| Ok(made.lifetime)).map(told),
            call::SET_ATTRIBUTES => {
                let attributes = number(input)?;
                self.with_made(|made| {
                    made.attributes = attributes;
                    Ok(())
                })
                .map(done)
            }
            call::ATTRIBUTES => self.with_made(|made| Ok(made.attributes)).map(told),
            _ => Err(NtStatus::INVALID_DEVICE_REQUEST),
        }
    }

    fn close(&self) {
        let made = self.made.lock().take();
        if let Some(made) = made.filter(|made| made.lifetime == lifetime::OF_HANDLE) {
            Session::current().hardware.device_left(&made.id);
        }
    }
}
