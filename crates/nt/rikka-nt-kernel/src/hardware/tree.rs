use std::sync::Arc;

use rikka_nt_abi::Guid;

use super::gamepads::Gamepad;
use super::property::{Properties, PropertyKey, Value, key};
use crate::drives::Disk;

pub(crate) const ROOT: &str = "HTREE\\ROOT\\0";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u32)]
pub(crate) enum ObjectKind {
    Interface = 1,
    Container = 2,
    Device = 3,
    InterfaceClass = 4,
    InstallerClass = 7,
}

#[derive(Clone, Debug)]
pub(crate) struct Object {
    pub(crate) id: String,
    pub(crate) properties: Properties,
}

#[derive(Clone, Debug)]
pub(crate) enum Behind {
    Nothing,
    Reports(Arc<Gamepad>),
    Disk(Disk),
    Controller(Arc<Gamepad>),
}

#[derive(Clone, Debug)]
pub(crate) struct Interface {
    pub(crate) class: Guid,
    pub(crate) reference: Option<String>,
    pub(crate) properties: Properties,
    pub(crate) behind: Behind,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Stage {
    Planned,
    Waiting(u32),
    Working,
}

pub(crate) mod problem {
    pub(crate) const FAILED_START: u32 = 10;
    pub(crate) const DISABLED: u32 = 22;
    pub(crate) const NOT_INSTALLED: u32 = 28;
}

#[derive(Clone, Debug)]
pub(crate) struct Device {
    pub(crate) id: String,
    pub(crate) parent: Option<String>,
    pub(crate) properties: Properties,
    pub(crate) interfaces: Vec<Interface>,
    pub(crate) stage: Stage,
}

impl Interface {
    pub(crate) fn plain(class: Guid) -> Self {
        Self::leading_to(class, Behind::Nothing)
    }

    pub(crate) fn leading_to(class: Guid, behind: Behind) -> Self {
        Self {
            class,
            reference: None,
            properties: Properties::default(),
            behind,
        }
    }

    pub(crate) fn is(&self, other: &Self) -> bool {
        self.class == other.class && self.reference == other.reference
    }
}

impl Device {
    pub(crate) fn interface_path(&self, interface: &Interface) -> String {
        let id = self.id.replace('\\', "#");
        let path = format!("\\\\?\\{id}#{}", interface.class.braced());
        match &interface.reference {
            Some(reference) => format!("{path}\\{reference}"),
            None => path,
        }
    }

    pub(crate) fn interface(&self, class: Guid) -> Option<&Interface> {
        self.interfaces
            .iter()
            .find(|interface| interface.class == class)
    }

    pub(crate) fn is(&self, id: &str) -> bool {
        self.id.eq_ignore_ascii_case(id)
    }

    pub(crate) fn enumerator(&self) -> &str {
        self.id.split('\\').next().unwrap_or_default()
    }

    pub(crate) fn status(&self) -> u32 {
        const IS_ROOT: u32 = 0x1;
        const HAS_DRIVER: u32 = 0x2;
        const IS_ENUMERATED: u32 = 0x4;
        const HAS_STARTED: u32 = 0x8;
        const HAS_PROBLEM: u32 = 0x400;
        const CAN_BE_DISABLED: u32 = 0x2000;
        const MADE_BY_NT: u32 = 0x0180_0000;
        let usual = if self.stage == Stage::Working {
            HAS_DRIVER | HAS_STARTED | MADE_BY_NT
        } else {
            HAS_PROBLEM | MADE_BY_NT
        };
        if self.parent.is_none() {
            usual | IS_ROOT
        } else {
            usual | IS_ENUMERATED | CAN_BE_DISABLED
        }
    }

    pub(crate) fn problem(&self) -> u32 {
        match self.stage {
            Stage::Waiting(problem) => problem,
            Stage::Planned | Stage::Working => 0,
        }
    }

    pub(crate) fn is_present(&self) -> bool {
        self.stage != Stage::Planned
    }

    fn container(&self) -> Guid {
        match self.properties.get(key::BASE_CONTAINER) {
            Some(Value::Id(container)) => *container,
            _ => THIS_MACHINE,
        }
    }
}

const THIS_MACHINE: Guid = Guid::new("00000000-0000-0000-ffff-ffffffffffff");

#[derive(Debug, Default)]
pub(crate) struct Tree {
    pub(crate) devices: Vec<Device>,
}

fn bare_path(path: &str) -> &str {
    path.strip_prefix("\\\\?\\")
        .or(path.strip_prefix("\\??\\"))
        .or(path.strip_prefix("\\\\.\\"))
        .unwrap_or(path)
}

impl Tree {
    pub(crate) fn device(&self, id: &str) -> Option<&Device> {
        self.devices.iter().find(|device| device.is(id))
    }

    pub(crate) fn device_mut(&mut self, id: &str) -> Option<&mut Device> {
        self.devices.iter_mut().find(|device| device.is(id))
    }

    pub(crate) fn children(&self, id: &str) -> impl Iterator<Item = &Device> {
        let is_child = move |device: &&Device| {
            let parent = device.parent.as_deref();
            parent.is_some_and(|parent| parent.eq_ignore_ascii_case(id))
        };
        self.devices.iter().filter(is_child)
    }

    pub(crate) fn sibling(&self, id: &str) -> Option<&Device> {
        let parent = self.device(id)?.parent.as_deref()?;
        let mut siblings = self.children(parent).skip_while(|device| !device.is(id));
        siblings.nth(1)
    }

    pub(crate) fn depth(&self, id: &str) -> Option<u32> {
        let mut device = self.device(id)?;
        let mut depth = 0;
        while let Some(parent) = device.parent.as_deref() {
            device = self.device(parent)?;
            depth += 1;
        }
        Some(depth)
    }

    pub(crate) fn interfaces(
        &self,
        class: Option<Guid>,
    ) -> impl Iterator<Item = (&Device, &Interface)> {
        let all = self
            .devices
            .iter()
            .flat_map(|device| device.interfaces.iter().map(move |one| (device, one)));
        all.filter(move |(_, interface)| class.is_none_or(|class| interface.class == class))
    }

    pub(crate) fn interface(&self, path: &str) -> Option<(&Device, &Interface)> {
        let path = bare_path(path);
        self.interfaces(None).find(|(device, interface)| {
            let known = device.interface_path(interface);
            bare_path(&known).eq_ignore_ascii_case(path)
        })
    }

    fn device_object(&self, device: &Device) -> Object {
        let ids = |devices: &mut dyn Iterator<Item = &Device>| {
            Value::texts(devices.map(|device| device.id.clone()))
        };
        let mut properties = device.properties.clone();
        properties.set(key::INSTANCE, Value::text(&device.id));
        properties.set(key::ENUMERATOR, Value::text(device.enumerator()));
        properties.set(key::STATUS, Value::Number(device.status()));
        properties.set(key::PROBLEM, Value::Number(device.problem()));
        properties.set(key::IS_PRESENT, Value::Flag(device.is_present()));
        properties.set(key::HAS_PROBLEM, Value::Flag(device.problem() != 0));
        let container = device.container();
        properties.set(key::CONTAINER, Value::Id(container));
        properties.set(
            key::IS_PART_OF_MACHINE,
            Value::Flag(container == THIS_MACHINE),
        );
        let name = [key::FRIENDLY_NAME, key::DESCRIPTION]
            .into_iter()
            .find_map(|key| device.properties.text(key));
        if let Some(name) = name {
            properties.set(key::NAME, Value::text(name));
        }
        if self.children(&device.id).next().is_some() {
            properties.set(key::CHILDREN, ids(&mut self.children(&device.id)));
        }
        if let Some(parent) = &device.parent {
            properties.set(key::PARENT, Value::text(parent));
            let siblings = || self.children(parent).filter(|other| other.id != device.id);
            if siblings().next().is_some() {
                properties.set(key::SIBLINGS, ids(&mut siblings()));
            }
        }
        Object {
            id: device.id.clone(),
            properties,
        }
    }

    fn interface_object(device: &Device, interface: &Interface) -> Object {
        let mut properties = interface
            .properties
            .clone()
            .with(key::INSTANCE, Value::text(&device.id))
            .with(key::INTERFACE_CLASS_ID, Value::Id(interface.class))
            .with(key::INTERFACE_IS_ENABLED, Value::Flag(true))
            .with(key::CONTAINER, Value::Id(device.container()));
        let name = [key::FRIENDLY_NAME, key::DESCRIPTION]
            .into_iter()
            .find_map(|key| device.properties.text(key));
        if let Some(name) = name {
            properties.set(key::NAME, Value::text(name));
        }
        Object {
            id: device.interface_path(interface),
            properties,
        }
    }

    pub(crate) fn objects(&self, kind: ObjectKind) -> Vec<Object> {
        match kind {
            ObjectKind::Device => {
                let all = self.devices.iter();
                all.map(|device| self.device_object(device)).collect()
            }
            ObjectKind::Interface => self
                .interfaces(None)
                .map(|(device, interface)| Self::interface_object(device, interface))
                .collect(),
            ObjectKind::Container => {
                let mut containers: Vec<Object> = Vec::new();
                for device in &self.devices {
                    let id = device.container().braced().to_string();
                    if containers.iter().any(|known| known.id == id) {
                        continue;
                    }
                    let name = device.properties.text(key::NAME_BY_BUS);
                    let name = name.or(device.properties.text(key::DESCRIPTION));
                    let properties = Properties::default()
                        .with(key::NAME, Value::text(name.unwrap_or_default()))
                        .with(key::CONTAINER, Value::Id(device.container()));
                    containers.push(Object { id, properties });
                }
                containers
            }
            ObjectKind::InterfaceClass => {
                let mut classes: Vec<Object> = Vec::new();
                for (device, interface) in self.interfaces(None) {
                    let id = interface.class.braced().to_string();
                    if classes.iter().any(|known| known.id == id) {
                        continue;
                    }
                    let first = Value::text(device.interface_path(interface));
                    let properties = Properties::default().with(key::DEFAULT_INTERFACE, first);
                    classes.push(Object { id, properties });
                }
                classes
            }
            ObjectKind::InstallerClass => Vec::new(),
        }
    }

    pub(crate) fn object(&self, kind: ObjectKind, id: &str) -> Option<Object> {
        match kind {
            ObjectKind::Device => self.device(id).map(|device| self.device_object(device)),
            ObjectKind::Interface => self
                .interface(id)
                .map(|(device, interface)| Self::interface_object(device, interface)),
            _ => self
                .objects(kind)
                .into_iter()
                .find(|object| object.id.eq_ignore_ascii_case(id)),
        }
    }

    pub(crate) fn set_property(&mut self, id: &str, key: PropertyKey, value: Option<Value>) {
        if let Some(device) = self.device_mut(id) {
            match value {
                Some(value) => device.properties.set(key, value),
                None => device.properties.remove(key),
            }
        }
    }
}
