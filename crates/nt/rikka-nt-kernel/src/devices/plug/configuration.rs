use std::sync::Arc;

use rikka_nt_abi::{Guid, Handle, NtStatus};

use super::changes;
use super::database::Shelf;
use super::input::Input;
use crate::devices::{Control, Device};
use crate::hardware::{self, Interface, ObjectKind, Properties, PropertyKey, Tree, Value, key};
use crate::io::{Progress, Request};
use crate::objects::Object;
use crate::process::Process;
use crate::registry::{Key, OpenKey, stored};
use crate::session::Session;
use crate::text::to_utf16_bytes;

mod call {
    pub(super) const DEVICE_LIST: u32 = 0x0047_0803;
    pub(super) const INTERFACE_LIST: u32 = 0x0047_0807;
    pub(super) const ENUMERATE: u32 = 0x0047_080b;
    pub(super) const PROPERTY_KEYS: u32 = 0x0047_080f;
    pub(super) const PROPERTY: u32 = 0x0047_0813;
    pub(super) const SET_PROPERTY: u32 = 0x0047_0817;
    pub(super) const OLD_PROPERTY: u32 = 0x0047_081b;
    pub(super) const SET_OLD_PROPERTY: u32 = 0x0047_081f;
    pub(super) const RELATED: u32 = 0x0047_0823;
    pub(super) const STATUS: u32 = 0x0047_0827;
    pub(super) const DEPTH: u32 = 0x0047_082b;
    pub(super) const SET_PROBLEM: u32 = 0x0047_082f;
    pub(super) const INTERFACE_ALIAS: u32 = 0x0047_083f;
    pub(super) const VALIDATE: u32 = 0x0047_0843;
    pub(super) const REMOVE: u32 = 0x0047_0833;
    pub(super) const REGISTER_INTERFACE: u32 = 0x0047_0837;
    pub(super) const UNREGISTER_INTERFACE: u32 = 0x0047_083b;
    pub(super) const CREATE_DEVICE: u32 = 0x0047_0847;
    pub(super) const UNINSTALL_DEVICE: u32 = 0x0047_084b;
    pub(super) const ACT: u32 = 0x0047_084f;
    pub(super) const DELETE_INTERFACE_KEY: u32 = 0x0047_0857;
    pub(super) const DELETE_DEVICE_KEY: u32 = 0x0047_085f;
    pub(super) const DELETE_CLASS_KEY: u32 = 0x0047_0867;
    pub(super) const OPEN_INTERFACE_KEY: u32 = 0x0047_0853;
    pub(super) const OPEN_DEVICE_KEY: u32 = 0x0047_085b;
    pub(super) const OPEN_CLASS_KEY: u32 = 0x0047_0863;
    pub(super) const OPEN_OBJECT_KEY: u32 = 0x0047_086b;
    pub(super) const CREATE_OBJECT: u32 = 0x0047_086f;
    pub(super) const DELETE_OBJECT: u32 = 0x0047_0873;
    pub(super) const OBJECT_LIST: u32 = 0x0047_0877;
}

mod thing {
    pub(super) const DEVICE: u32 = 1;
    pub(super) const INSTALLER_CLASS: u32 = 2;
    pub(super) const INTERFACE_CLASS: u32 = 3;
    pub(super) const INTERFACE: u32 = 4;
    pub(super) const CONTAINER: u32 = 5;
}

const CLASSES: &str = "\\REGISTRY\\MACHINE\\SYSTEM\\ControlSet001\\Control\\Class";
const INTERFACE_CLASSES: &str =
    "\\REGISTRY\\MACHINE\\SYSTEM\\ControlSet001\\Control\\DeviceClasses";

#[derive(Debug)]
pub(super) struct Configuration;

impl Device for Configuration {
    fn control(&self, call: Control, _request: &Arc<Request>) -> Result<Progress, NtStatus> {
        let mut input = Input::new(&call.input);
        input.skip()?;
        let bytes = match call.code {
            call::DEVICE_LIST => devices(&mut input)?.into_bytes(call.capacity),
            call::INTERFACE_LIST => interfaces(&mut input)?.into_bytes(call.capacity),
            call::ENUMERATE => enumerate(&mut input)?.into_bytes(call.capacity),
            call::PROPERTY_KEYS => property_keys(&mut input)?.into_bytes(call.capacity),
            call::PROPERTY => property(&mut input)?.into_bytes(call.capacity),
            call::OLD_PROPERTY => old_property(&mut input)?.into_bytes(call.capacity),
            call::RELATED => related(&mut input)?.into_bytes(call.capacity),
            call::INTERFACE_ALIAS => alias(&mut input)?.into_bytes(call.capacity),
            call::SET_PROPERTY => words(set_property(&mut input), &[]),
            call::SET_OLD_PROPERTY => words(set_old_property(&mut input), &[]),
            call::VALIDATE => words(validate(&mut input), &[]),
            call::SET_PROBLEM | call::UNREGISTER_INTERFACE => words(Ok(()), &[]),
            call::ACT => words(changes::act(&mut input), &[]),
            call::REMOVE => changes::remove(&mut input)?.into_bytes(call.capacity),
            call::CREATE_DEVICE => changes::create(&mut input)?.into_bytes(call.capacity),
            call::UNINSTALL_DEVICE => words(changes::uninstall(&mut input), &[]),
            call::REGISTER_INTERFACE => {
                changes::register_interface(&mut input)?.into_bytes(call.capacity)
            }
            call::DELETE_DEVICE_KEY => words(delete_key(device_key(&mut input)), &[]),
            call::DELETE_CLASS_KEY => words(delete_key(class_key(&mut input)), &[]),
            call::DELETE_INTERFACE_KEY => words(delete_key(interface_key(&mut input)), &[]),
            call::STATUS => {
                let status = of_device(&mut input, |_, device| {
                    let status = [device.status(), device.problem()];
                    device.is_present().then_some(status)
                })?;
                numbered(status.and_then(|status| status.ok_or(NtStatus::NO_SUCH_DEVICE)))
            }
            call::DEPTH => {
                let depth = of_device(&mut input, |tree, device| tree.depth(&device.id))?;
                numbered(depth.map(|depth| [depth.unwrap_or_default()]))
            }
            call::OPEN_DEVICE_KEY => handed(device_key(&mut input)),
            call::OPEN_CLASS_KEY => handed(class_key(&mut input)),
            call::OPEN_INTERFACE_KEY => handed(interface_key(&mut input)),
            call::OPEN_OBJECT_KEY => handed(object_key(&mut input)),
            call::CREATE_OBJECT => words(create_object(&mut input), &[]),
            call::DELETE_OBJECT => words(delete_object(&mut input), &[]),
            call::OBJECT_LIST => objects(&mut input)?.into_bytes(call.capacity),
            code => {
                tracing::warn!(
                    code = format_args!("{code:#x}"),
                    input = format_args!("{:x?}", call.input),
                    capacity = call.capacity,
                    "unknown configuration call"
                );
                return Err(NtStatus::INVALID_DEVICE_REQUEST);
            }
        };
        Ok(Progress::done(bytes))
    }
}

fn words(done: Result<(), NtStatus>, numbers: &[u32]) -> Vec<u8> {
    let len = (numbers.len() + 2) * size_of::<u32>();
    let status = done.err().unwrap_or(NtStatus::SUCCESS);
    [len as u32, status.0]
        .iter()
        .chain(numbers)
        .flat_map(|word| word.to_le_bytes())
        .collect()
}

fn numbered<const N: usize>(numbers: Result<[u32; N], NtStatus>) -> Vec<u8> {
    match numbers {
        Ok(numbers) => words(Ok(()), &numbers),
        Err(status) => words(Err(status), &[0; N]),
    }
}

fn handed(key: Result<(Arc<Key>, u32), NtStatus>) -> Vec<u8> {
    let handle = key.map(|(key, access)| {
        let object = Arc::new(Object::Key(OpenKey::new(key, None)));
        let Handle(handle) = Process::current().handles.insert(object, access, false);
        [handle as u32, 0]
    });
    numbered(handle)
}

pub(super) struct Answer {
    status: NtStatus,
    kind: u32,
    contents: Vec<u8>,
}

impl Answer {
    const LEN: usize = 0x14;
    const CONTENTS_AT: usize = 0x10;

    fn new(kind: u32, contents: Vec<u8>) -> Self {
        Self {
            status: NtStatus::SUCCESS,
            kind,
            contents,
        }
    }

    pub(super) fn failed(status: NtStatus) -> Self {
        Self {
            status,
            kind: 0,
            contents: Vec::new(),
        }
    }

    pub(super) fn of_text(text: &str) -> Self {
        Self::new(0, to_utf16_bytes(&format!("{text}\0")))
    }

    fn of_list(texts: Vec<String>) -> Self {
        Self::new(0, Value::Texts(texts).bytes())
    }

    fn into_bytes(self, capacity: usize) -> Vec<u8> {
        let fits = capacity >= Self::LEN + self.contents.len();
        let status = if fits || !self.status.is_success() {
            self.status
        } else {
            NtStatus::BUFFER_TOO_SMALL
        };
        let len = self.contents.len() as u32;
        let mut bytes: Vec<u8> = [Self::LEN as u32, status.0, len, self.kind]
            .iter()
            .flat_map(|word| word.to_le_bytes())
            .collect();
        debug_assert_eq!(bytes.len(), Self::CONTENTS_AT);
        if status.is_success() {
            bytes.extend(self.contents);
        }
        bytes.resize(bytes.len().max(Self::LEN), 0);
        bytes.truncate(capacity);
        bytes
    }
}

fn of_device<T>(
    input: &mut Input<'_>,
    find: impl FnOnce(&Tree, &hardware::Device) -> T,
) -> Result<Result<T, NtStatus>, NtStatus> {
    let (_flags, _kind) = (input.word()?, input.word()?);
    let id = input.name()?;
    let tree = Session::current().hardware.tree();
    let device = tree.device(&id).ok_or(NtStatus::NO_SUCH_DEVICE);
    Ok(device.map(|device| find(&tree, device)))
}

fn devices(input: &mut Input<'_>) -> Result<Answer, NtStatus> {
    const KINDS: u32 = 0xffff;
    const ALL: u32 = 0;
    const OF_ENUMERATOR: u32 = 1;
    const OF_SERVICE: u32 = 2;
    const BUS_RELATIONS: u32 = 0x20;
    const OF_CLASS: u32 = 0x200;
    const ONLY_PRESENT: u32 = 0x100;
    let flags = input.word()?;
    let filter = input.text()?;
    let hardware = &Session::current().hardware;
    let tree = hardware.tree();
    let is_wanted = |device: &&hardware::Device| {
        let Some(filter) = filter.as_deref() else {
            return true;
        };
        let has = |key| match device.properties.get(key) {
            Some(Value::Text(text)) => text.eq_ignore_ascii_case(filter),
            Some(Value::Id(id)) => id.braced().to_string().eq_ignore_ascii_case(filter),
            _ => false,
        };
        if flags & ONLY_PRESENT != 0 && !device.is_present() {
            return false;
        }
        match flags & KINDS & !ONLY_PRESENT {
            OF_ENUMERATOR => {
                let head = device.id.get(..filter.len());
                let rest = device.id.get(filter.len()..).unwrap_or_default();
                head.is_some_and(|head| head.eq_ignore_ascii_case(filter))
                    && (rest.is_empty() || rest.starts_with('\\'))
            }
            OF_SERVICE => has(key::SERVICE),
            OF_CLASS => has(key::CLASS_ID),
            BUS_RELATIONS => device
                .parent
                .as_deref()
                .is_some_and(|parent| parent.eq_ignore_ascii_case(filter)),
            ALL => true,
            _ => false,
        }
    };
    let ids = tree.devices.iter().filter(is_wanted);
    Ok(Answer::of_list(
        ids.map(|device| device.id.clone()).collect(),
    ))
}

fn interfaces(input: &mut Input<'_>) -> Result<Answer, NtStatus> {
    let _flags = input.word()?;
    let class = input.id()?;
    let of = input.text()?;
    let tree = Session::current().hardware.tree();
    let paths = tree
        .interfaces(Some(class))
        .filter(|(device, _)| of.as_deref().is_none_or(|id| device.is(id)))
        .map(|(device, interface)| device.interface_path(interface));
    Ok(Answer::of_list(paths.collect()))
}

fn enumerate(input: &mut Input<'_>) -> Result<Answer, NtStatus> {
    const ENUMERATORS: u32 = 1;
    const INSTALLER_CLASSES: u32 = 2;
    const INTERFACES: u32 = 3;
    let _flags = input.word()?;
    let (kind, index) = (input.word()?, input.word()? as usize);
    let session = Session::current();
    let names = |path: &str| {
        let key = session.registry.open(None, path)?;
        key.subkey_names()
    };
    let name = match kind {
        ENUMERATORS => {
            let tree = session.hardware.tree();
            let mut all: Vec<_> = tree.devices.iter().map(|one| one.enumerator()).collect();
            all.sort_unstable();
            all.dedup();
            all.get(index).map(|name| (*name).to_owned())
        }
        INSTALLER_CLASSES => names(CLASSES)?.get(index).cloned(),
        INTERFACES => names(INTERFACE_CLASSES)?.get(index).cloned(),
        _ => return Err(NtStatus::INVALID_PARAMETER),
    };
    Ok(name.map_or_else(
        || Answer::failed(NtStatus::NO_MORE_ENTRIES),
        |name| Answer::of_text(&name),
    ))
}

fn class_properties(id: &str) -> Result<Properties, NtStatus> {
    const INDIRECT: u32 = 0x19;
    const EXPANDED: u32 = 2;
    let path = format!("{CLASSES}\\{id}");
    let class = Session::current().registry.open(None, &path)?;
    let text = |name: &str| {
        let value = class.value(name)?;
        let text = crate::text::from_utf16_bytes(&value.data).ok()?;
        let text = text.trim_end_matches('\0').to_owned();
        Some(if text.starts_with('@') && value.kind <= EXPANDED {
            Value::Raw(INDIRECT, to_utf16_bytes(&format!("{text}\0")))
        } else {
            Value::Text(text)
        })
    };
    let mut properties = Properties::default();
    for (key, value) in [
        (key::NAME, text("ClassDesc").or_else(|| text(""))),
        (key::CLASS_NAME, text("ClassDesc").or_else(|| text(""))),
        (key::CLASS_SHORT_NAME, text("Class")),
        (key::CLASS_ICON, text("Icon")),
    ] {
        if let Some(value) = value {
            properties.set(key, value);
        }
    }
    Ok(properties)
}

pub(super) fn installer_classes() -> Result<Vec<hardware::Object>, NtStatus> {
    let key = Session::current().registry.open(None, CLASSES)?;
    let names = key.subkey_names()?;
    let classes = names.iter().filter_map(|id| {
        Some(hardware::Object {
            id: id.clone(),
            properties: class_properties(id).ok()?,
        })
    });
    Ok(classes.collect())
}

fn properties_of(kind: u32, id: &str) -> Result<Properties, NtStatus> {
    let kind = match kind {
        thing::DEVICE => ObjectKind::Device,
        thing::INTERFACE => ObjectKind::Interface,
        thing::INTERFACE_CLASS => ObjectKind::InterfaceClass,
        thing::CONTAINER => ObjectKind::Container,
        thing::INSTALLER_CLASS => return class_properties(id),
        _ => return Err(NtStatus::NOT_SUPPORTED),
    };
    let object = Session::current().hardware.tree().object(kind, id);
    object
        .map(|object| object.properties)
        .ok_or(NtStatus::NO_SUCH_DEVICE)
}

fn shelved(input: &mut Input<'_>) -> Result<(Shelf, String), NtStatus> {
    let _flags = input.word()?;
    let shelf = Shelf::of(input.word()?).ok_or(NtStatus::NOT_SUPPORTED)?;
    Ok((shelf, input.name()?))
}

fn create_object(input: &mut Input<'_>) -> Result<(), NtStatus> {
    let (shelf, name) = shelved(input)?;
    shelf.ensure(&name).map(drop)
}

fn delete_object(input: &mut Input<'_>) -> Result<(), NtStatus> {
    let (shelf, name) = shelved(input)?;
    shelf.delete(&name)
}

fn objects(input: &mut Input<'_>) -> Result<Answer, NtStatus> {
    let _flags = input.word()?;
    let shelf = Shelf::of(input.word()?);
    Ok(shelf.map_or_else(
        || Answer::failed(NtStatus::NOT_SUPPORTED),
        |shelf| Answer::of_list(shelf.names()),
    ))
}

fn object_key(input: &mut Input<'_>) -> Result<(Arc<Key>, u32), NtStatus> {
    let request = KeyRequest::read(input)?;
    if matches!(
        request.kind,
        thing::INSTALLER_CLASS | thing::INTERFACE_CLASS
    ) {
        return request.open_class();
    }
    let shelf = Shelf::of(request.kind).ok_or(NtStatus::NOT_SUPPORTED)?;
    let name = request.name.as_deref().unwrap_or_default();
    let key = if request.creates {
        shelf.ensure(name)
    } else {
        shelf.open(name)
    };
    Ok((key?, request.access))
}

fn property_keys(input: &mut Input<'_>) -> Result<Answer, NtStatus> {
    let _flags = input.word()?;
    let kind = input.word()?;
    let id = input.name()?;
    if let Some(shelf) = Shelf::of(kind) {
        return Ok(shelf
            .property_keys(&id)
            .map_or_else(Answer::failed, |keys| {
                Answer::new(0, keys.into_iter().flat_map(PropertyKey::bytes).collect())
            }));
    }
    Ok(match properties_of(kind, &id) {
        Ok(properties) => {
            let keys = properties.iter().flat_map(|(key, _)| key.bytes());
            Answer::new(0, keys.collect())
        }
        Err(status) => Answer::failed(status),
    })
}

fn answer_property(
    properties: Result<Properties, NtStatus>,
    key: PropertyKey,
    tell: impl FnOnce(&Value) -> (u32, Vec<u8>),
) -> Answer {
    match properties {
        Ok(properties) => match properties.get(key) {
            Some(value) => {
                let (kind, contents) = tell(value);
                Answer::new(kind, contents)
            }
            None => Answer::failed(NtStatus::NOT_FOUND),
        },
        Err(status) => Answer::failed(status),
    }
}

fn property(input: &mut Input<'_>) -> Result<Answer, NtStatus> {
    let _flags = input.word()?;
    let kind = input.word()?;
    let id = input.name()?;
    let key = input.property()?;
    if let Some(shelf) = Shelf::of(kind) {
        let found = shelf.property(&id, key);
        return Ok(found.map_or_else(Answer::failed, |(kind, bytes)| Answer::new(kind, bytes)));
    }
    let tell = |value: &Value| (value.kind(), value.bytes());
    Ok(answer_property(properties_of(kind, &id), key, tell))
}

fn old_key(kind: u32, number: u32) -> PropertyKey {
    if kind == thing::INSTALLER_CLASS {
        PropertyKey::of_class_number(number)
    } else {
        PropertyKey::of_number(number)
    }
}

fn old_property(input: &mut Input<'_>) -> Result<Answer, NtStatus> {
    let _flags = input.word()?;
    let kind = input.word()?;
    let id = input.name()?;
    let key = old_key(kind, input.word()?);
    let properties = properties_of(kind, &id);
    Ok(answer_property(properties, key, Value::in_registry))
}

fn change(kind: u32, id: &str, key: PropertyKey, value: Value) -> Result<(), NtStatus> {
    if kind == thing::DEVICE {
        let is_removal = matches!(&value, Value::Raw(_, bytes) if bytes.is_empty());
        let mut tree = Session::current().hardware.tree();
        if tree.device(id).is_none() {
            return Err(NtStatus::NO_SUCH_DEVICE);
        }
        let value = match value {
            Value::Raw(kind, bytes) => Value::given(kind, bytes),
            value => value,
        };
        let value = match (&value, key) {
            (Value::Text(text), key::CLASS_ID) => Guid::parse(text).map_or(value, Value::Id),
            _ => value,
        };
        tree.set_property(id, key, (!is_removal).then_some(value));
        let changed = tree.device(id).cloned();
        drop(tree);
        if let Some(device) = changed {
            return device.describe(&Session::current().registry);
        }
    }
    Ok(())
}

fn set_property(input: &mut Input<'_>) -> Result<(), NtStatus> {
    let _flags = input.word()?;
    let kind = input.word()?;
    let id = input.name()?;
    let key = input.property()?;
    let (value_kind, bytes) = (input.word()?, input.contents()?);
    if let Some(shelf) = Shelf::of(kind) {
        return shelf.set_property(&id, key, value_kind, bytes);
    }
    change(kind, &id, key, Value::Raw(value_kind, bytes))
}

fn set_old_property(input: &mut Input<'_>) -> Result<(), NtStatus> {
    let _flags = input.word()?;
    let kind = input.word()?;
    let id = input.name()?;
    let key = old_key(kind, input.word()?);
    let value_kind = match input.word()? {
        stored::TEXT => hardware::kind::TEXT,
        stored::TEXTS => hardware::kind::TEXTS,
        stored::NUMBER => hardware::kind::NUMBER,
        _ => hardware::kind::BYTES,
    };
    change(kind, &id, key, Value::Raw(value_kind, input.contents()?))
}

fn related(input: &mut Input<'_>) -> Result<Answer, NtStatus> {
    const PARENT: u32 = 1;
    const CHILD: u32 = 2;
    const SIBLING: u32 = 3;
    let (_flags, _kind) = (input.word()?, input.word()?);
    let id = input.name()?;
    let relation = input.word()?;
    let tree = Session::current().hardware.tree();
    let found = match relation {
        PARENT => tree.device(&id).and_then(|device| device.parent.clone()),
        CHILD => tree.children(&id).next().map(|device| device.id.clone()),
        SIBLING => tree.sibling(&id).map(|device| device.id.clone()),
        _ => return Err(NtStatus::INVALID_PARAMETER),
    };
    Ok(found.map_or_else(
        || Answer::failed(NtStatus::NO_SUCH_DEVICE),
        |id| Answer::of_text(&id),
    ))
}

fn alias(input: &mut Input<'_>) -> Result<Answer, NtStatus> {
    let _flags = input.word()?;
    let class = input.id()?;
    let path = input.name()?;
    let tree = Session::current().hardware.tree();
    let found = tree
        .interface(&path)
        .and_then(|(device, _)| Some(device.interface_path(device.interface(class)?)));
    Ok(found.map_or_else(
        || Answer::failed(NtStatus::OBJECT_NAME_NOT_FOUND),
        |path| Answer::of_text(&path),
    ))
}

fn validate(input: &mut Input<'_>) -> Result<(), NtStatus> {
    let _flags = input.word()?;
    let kind = input.word()?;
    let id = input.name()?;
    properties_of(kind, &id).map(drop)
}

struct KeyRequest {
    flags: u32,
    kind: u32,
    name: Option<String>,
    access: u32,
    creates: bool,
}

impl KeyRequest {
    fn read(input: &mut Input<'_>) -> Result<Self, NtStatus> {
        const CREATES: u32 = 1;
        Ok(Self {
            flags: input.word()?,
            kind: input.word()?,
            name: input.text()?,
            access: input.word()?,
            creates: input.word()? == CREATES,
        })
    }

    fn open(&self, path: &str) -> Result<(Arc<Key>, u32), NtStatus> {
        let registry = &Session::current().registry;
        let key = if self.creates {
            registry.ensure(path)
        } else {
            registry.open(None, path)
        };
        Ok((key?, self.access))
    }

    fn open_class(&self) -> Result<(Arc<Key>, u32), NtStatus> {
        let root = if self.kind == thing::INTERFACE_CLASS {
            INTERFACE_CLASSES
        } else {
            CLASSES
        };
        match &self.name {
            Some(name) => self.open(&format!("{root}\\{name}")),
            None => self.open(root),
        }
    }
}

fn device_key(input: &mut Input<'_>) -> Result<(Arc<Key>, u32), NtStatus> {
    const PART: u32 = 0xff;
    const OF_DEVICE: u32 = 0x11;
    const OF_DRIVER: u32 = 0x12;
    let request = KeyRequest::read(input)?;
    let id = request.name.as_deref().unwrap_or_default();
    if request.creates && request.flags & PART == OF_DRIVER {
        changes::ensure_driver_key(id)?;
    }
    let path = {
        let tree = Session::current().hardware.tree();
        let device = tree.device(id).ok_or(NtStatus::NO_SUCH_DEVICE)?;
        match request.flags & PART {
            OF_DEVICE => format!("{}\\Device Parameters", device.registry_path()),
            OF_DRIVER => device
                .driver_path()
                .ok_or(NtStatus::OBJECT_NAME_NOT_FOUND)?,
            _ => return Err(NtStatus::OBJECT_NAME_NOT_FOUND),
        }
    };
    request.open(&path)
}

fn delete_key(key: Result<(Arc<Key>, u32), NtStatus>) -> Result<(), NtStatus> {
    let (key, _) = key?;
    Session::current().registry.delete_tree(&key)
}

fn class_key(input: &mut Input<'_>) -> Result<(Arc<Key>, u32), NtStatus> {
    KeyRequest::read(input)?.open_class()
}

fn interface_key(input: &mut Input<'_>) -> Result<(Arc<Key>, u32), NtStatus> {
    let mut request = KeyRequest::read(input)?;
    request.creates = true;
    let path = request.name.as_deref().unwrap_or_default();
    let path = {
        let tree = Session::current().hardware.tree();
        let found = tree.interface(path);
        let (device, interface) = found.ok_or(NtStatus::OBJECT_NAME_NOT_FOUND)?;
        let name = device.interface_path(&Interface::plain(interface.class));
        format!(
            "{INTERFACE_CLASSES}\\{}\\{}\\#{}\\Device Parameters",
            interface.class.braced(),
            name.replace("\\\\?\\", "##?#"),
            interface.reference.as_deref().unwrap_or_default(),
        )
    };
    request.open(&path)
}
