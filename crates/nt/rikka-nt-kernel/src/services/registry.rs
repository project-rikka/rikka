use crate::text::to_utf16_bytes;
use std::sync::Arc;

use rikka_nt_abi::{Handle, IoStatusBlock, NtStatus, ObjectAttributes, UnicodeString};

use super::arguments::{DONE, Flag, Reply};
use super::room;
use super::sync::{create, open};
use crate::cpu::{User, copy_in, copy_out};
use crate::drivers::{self, KeyDeed};
use crate::files::{File, Location, locate, refused};
use crate::io::{BlockForm, Request, Target};
use crate::objects::{Event, Foreign, Name, Object, read_text};
use crate::process::Process;
use crate::registry::{
    Key, KeyValue, Mount, NOTIFY_ENUM_DIR, OpenKey, Transaction, WatchPlace, hive_of,
};
use crate::session::Session;

const CREATED_NEW_KEY: u32 = 1;
const OPENED_EXISTING_KEY: u32 = 2;
const KEY_DELETED: NtStatus = NtStatus(0xc000_017c);

const KEY_BASIC: u32 = 0;
const KEY_NODE: u32 = 1;
const KEY_FULL: u32 = 2;
const KEY_NAME: u32 = 3;
const KEY_CACHED: u32 = 4;
const KEY_HANDLE_TAGS: u32 = 7;

const VALUE_BASIC: u32 = 0;
const VALUE_FULL: u32 = 1;
const VALUE_PARTIAL: u32 = 2;
const VALUE_FULL_ALIGNED: u32 = 3;
const VALUE_PARTIAL_ALIGNED: u32 = 4;

const NO_CLASS: u32 = u32::MAX;

fn utf16_len(text: &str) -> u32 {
    text.encode_utf16().count() as u32 * 2
}

struct Record {
    fixed: Vec<u8>,
    tail: Vec<u8>,
}

impl Record {
    fn new(fields: &[u32], tail: Vec<u8>) -> Self {
        Self {
            fixed: fields
                .iter()
                .flat_map(|field| field.to_le_bytes())
                .collect(),
            tail,
        }
    }

    fn timed(written: u64, fields: &[u32], tail: Vec<u8>) -> Self {
        let mut record = Self::new(fields, tail);
        record.fixed.splice(0..0, written.to_le_bytes());
        record
    }

    fn reply(self, to: User<u8>, len: u32, returned: User<u32>) -> Reply {
        let needed = self.fixed.len() + self.tail.len();
        returned.write(needed as u32)?;
        let len = len as usize;
        if len < self.fixed.len() {
            return Err(NtStatus::BUFFER_TOO_SMALL);
        }
        to.write_all(&self.fixed)?;
        let room = (len - self.fixed.len()).min(self.tail.len());
        to.byte_offset(self.fixed.len())
            .write_all(&self.tail[..room])?;
        if room < self.tail.len() {
            Err(NtStatus::BUFFER_OVERFLOW)
        } else {
            DONE
        }
    }
}

fn key(handle: Handle) -> Result<Arc<Key>, NtStatus> {
    open_key_of(handle).map(|open| open.key)
}

fn open_key_of(handle: Handle) -> Result<OpenKey, NtStatus> {
    let process = Process::current();
    Session::current().registry.follow();
    match &*process.handles.get(handle)? {
        Object::Key(open) if open.key.is_deleted() => Err(KEY_DELETED),
        Object::Key(open) => Ok(open.clone()),
        _ => Err(NtStatus::OBJECT_TYPE_MISMATCH),
    }
}

fn root_key(name: &Name) -> Result<Option<Arc<Key>>, NtStatus> {
    match name.root.as_deref() {
        None => Ok(None),
        Some(Object::Key(open)) => Ok(Some(open.key.clone())),
        Some(_) => Err(NtStatus::OBJECT_TYPE_MISMATCH),
    }
}

fn wanted(attributes: User<ObjectAttributes>) -> Result<(Name, Option<Arc<Key>>), NtStatus> {
    let name = Name::read(attributes)?;
    let from = root_key(&name)?;
    let session = Session::current();
    session.demands.note_wanted(&session.registry, &name.path)?;
    Ok((name, from))
}

fn hand_out(to: User<Handle>, key: OpenKey, access: u32, name: &Name) -> Result<(), NtStatus> {
    let object = Arc::new(Object::Key(key));
    to.write(
        Process::current()
            .handles
            .insert(object, access, name.is_inherited()),
    )
}

fn transaction(handle: Handle) -> Result<Arc<Transaction>, NtStatus> {
    Process::current().handles.get(handle)?.expect_foreign()
}

fn ask_drivers(key: Option<&Key>, name: &str, deed: KeyDeed<'_>) -> Result<(), NtStatus> {
    drivers::key_asked(key.map_or("", |key| &key.path), name, deed)
}

pub(super) fn create_transaction(
    handle: User<Handle>,
    access: u32,
    attributes: User<ObjectAttributes>,
) -> Reply {
    create(handle, access, attributes, |_| {
        Ok(Object::Foreign(Foreign {
            kind: TRANSACTION,
            data: Arc::new(Transaction::default()),
        }))
    })
}

const TRANSACTION: &str = "RegistryTransaction";

pub(super) fn open_transaction(
    handle: User<Handle>,
    access: u32,
    attributes: User<ObjectAttributes>,
) -> Reply {
    open(handle, access, attributes, |object| {
        object.kind_name() == TRANSACTION
    })
}

pub(super) fn commit_transaction(handle: Handle) -> Reply {
    transaction(handle)?.commit()?;
    DONE
}

pub(super) fn roll_back_transaction(handle: Handle) -> Reply {
    transaction(handle)?.roll_back()?;
    DONE
}

pub(super) fn open_key(
    handle: User<Handle>,
    access: u32,
    attributes: User<ObjectAttributes>,
) -> Reply {
    open_within(handle, access, attributes, None)
}

pub(super) fn open_key_transacted(
    handle: User<Handle>,
    access: u32,
    attributes: User<ObjectAttributes>,
    within: Handle,
) -> Reply {
    open_within(handle, access, attributes, Some(transaction(within)?))
}

pub(super) fn open_key_transacted_extended(
    handle: User<Handle>,
    access: u32,
    attributes: User<ObjectAttributes>,
    _options: u32,
    within: Handle,
) -> Reply {
    open_key_transacted(handle, access, attributes, within)
}

fn open_within(
    handle: User<Handle>,
    access: u32,
    attributes: User<ObjectAttributes>,
    transaction: Option<Arc<Transaction>>,
) -> Reply {
    let (name, from) = wanted(attributes)?;
    ask_drivers(from.as_deref(), &name.path, KeyDeed::Open { access })?;
    let key = Session::current()
        .registry
        .open(from.as_ref(), &name.path)
        .inspect_err(|_| tracing::trace!(path = name.path, "no such key"))?;
    tracing::trace!(path = key.path, "key opened");
    hand_out(handle, OpenKey::new(key, transaction), access, &name)?;
    DONE
}

pub(super) fn open_key_extended(
    handle: User<Handle>,
    access: u32,
    attributes: User<ObjectAttributes>,
    _options: u32,
) -> Reply {
    open_key(handle, access, attributes)
}

pub(super) fn create_key(
    handle: User<Handle>,
    access: u32,
    attributes: User<ObjectAttributes>,
    _title: u32,
    class: User<UnicodeString>,
    options: u32,
    disposition: User<u32>,
) -> Reply {
    let target = (handle, access, attributes);
    create_within(target, class, options, disposition, None)
}

#[allow(clippy::too_many_arguments)]
pub(super) fn create_key_transacted(
    handle: User<Handle>,
    access: u32,
    attributes: User<ObjectAttributes>,
    _title: u32,
    class: User<UnicodeString>,
    options: u32,
    within: Handle,
    disposition: User<u32>,
) -> Reply {
    let target = (handle, access, attributes);
    let transaction = Some(transaction(within)?);
    create_within(target, class, options, disposition, transaction)
}

fn create_within(
    (handle, access, attributes): (User<Handle>, u32, User<ObjectAttributes>),
    class: User<UnicodeString>,
    options: u32,
    disposition: User<u32>,
    transaction: Option<Arc<Transaction>>,
) -> Reply {
    const VOLATILE: u32 = 1;
    let (name, from) = wanted(attributes)?;
    let class = class.given().map_or(Ok(String::new()), read_text)?;
    ask_drivers(from.as_deref(), &name.path, KeyDeed::Create { access })?;
    let (key, is_new) = Session::current().registry.create(
        from.as_ref(),
        &name.path,
        options & VOLATILE != 0,
        &class,
    )?;
    let open = OpenKey::new(key, transaction);
    if is_new {
        open.note_created();
    }
    hand_out(handle, open, access, &name)?;
    if is_new && let Some(descriptor) = User::new(attributes.read()?.security_descriptor).given() {
        super::object::secure_new(handle.read()?, descriptor)?;
    }
    if let Some(disposition) = disposition.given() {
        disposition.write(if is_new {
            CREATED_NEW_KEY
        } else {
            OPENED_EXISTING_KEY
        })?;
    }
    DONE
}

pub(super) fn delete_key(handle: Handle) -> Reply {
    let open = open_key_of(handle)?;
    ask_drivers(Some(&open.key), "", KeyDeed::Delete)?;
    open.delete()?;
    Session::current().demands.note_deleted(&open.key);
    DONE
}

fn value_record(class: u32, value: KeyValue) -> Result<Record, NtStatus> {
    let data_len = value.data.len() as u32;
    let name = to_utf16_bytes(&value.name);
    let name_len = name.len() as u32;
    Ok(match class {
        VALUE_BASIC => Record::new(&[0, value.kind, name_len], name),
        VALUE_FULL | VALUE_FULL_ALIGNED => {
            let header = 5 * size_of::<u32>();
            let data_at = (header + name.len()).next_multiple_of(8);
            let mut tail = name;
            tail.resize(data_at - header, 0);
            tail.extend(value.data);
            Record::new(&[0, value.kind, data_at as u32, data_len, name_len], tail)
        }
        VALUE_PARTIAL => Record::new(&[0, value.kind, data_len], value.data),
        VALUE_PARTIAL_ALIGNED => Record::new(&[value.kind, data_len], value.data),
        _ => return Err(NtStatus::INVALID_PARAMETER),
    })
}

fn touch(to: User<u8>, len: u32, returned: User<u32>) -> Result<(), NtStatus> {
    room::touch(to, len.into(), 4)?;
    returned.write(returned.read()?)
}

pub(super) fn query_value(
    handle: Handle,
    name: User<UnicodeString>,
    class: u32,
    to: User<u8>,
    len: u32,
    returned: User<u32>,
) -> Reply {
    let key = key(handle)?;
    touch(to, len, returned)?;
    let name = read_text(name)?;
    ask_drivers(Some(&key), &name, KeyDeed::QueryValue { class, room: len })?;
    let value = key.value(&name).ok_or_else(|| {
        tracing::trace!(path = key.path, name, "no such value");
        NtStatus::OBJECT_NAME_NOT_FOUND
    })?;
    let value = Process::current().nls.as_told(&key, value);
    value_record(class, value)?.reply(to, len, returned)
}

pub(super) fn enumerate_value(
    handle: Handle,
    index: u32,
    class: u32,
    to: User<u8>,
    len: u32,
    returned: User<u32>,
) -> Reply {
    let key = key(handle)?;
    touch(to, len, returned)?;
    ask_drivers(
        Some(&key),
        "",
        KeyDeed::EnumerateValues { class, room: len },
    )?;
    let value = key
        .value_at(index as usize)
        .ok_or(NtStatus::NO_MORE_ENTRIES)?;
    let value = Process::current().nls.as_told(&key, value);
    value_record(class, value)?.reply(to, len, returned)
}

pub(super) fn set_value(
    handle: Handle,
    name: User<UnicodeString>,
    _title: u32,
    kind: u32,
    from: User<u8>,
    len: u32,
) -> Reply {
    let mut data = vec![0; len as usize];
    copy_in(from.address(), &mut data)?;
    let open = open_key_of(handle)?;
    let name = read_text(name)?;
    let deed = KeyDeed::SetValue { kind, data: &data };
    ask_drivers(Some(&open.key), &name, deed)?;
    open.set_value(name, kind, data)?;
    DONE
}

pub(super) fn delete_value(handle: Handle, name: User<UnicodeString>) -> Reply {
    let open = open_key_of(handle)?;
    let name = read_text(name)?;
    ask_drivers(Some(&open.key), &name, KeyDeed::DeleteValue)?;
    open.delete_value(name)?;
    DONE
}

#[allow(clippy::too_many_arguments)]
pub(super) fn watch(
    handle: Handle,
    event: Handle,
    routine: u64,
    context: u64,
    block: User<IoStatusBlock>,
    filter: u32,
    covers_subtree: Flag,
    to: u64,
    len: u32,
    is_asynchronous: Flag,
) -> Reply {
    let target = Target {
        event,
        routine,
        context,
        block,
        form: BlockForm::Own,
        to,
        len: len as usize,
    };
    watch_keys(handle, &[], target, filter, covers_subtree, is_asynchronous)
}

fn watch_keys(
    handle: Handle,
    others: &[Arc<Key>],
    target: Target,
    filter: u32,
    Flag(covers_subtree): Flag,
    Flag(is_asynchronous): Flag,
) -> Reply {
    const KINDS: u32 = 0xf;
    const OUTLIVES_THREAD: u32 = 0x1000_0000;
    if filter & KINDS == 0 || filter & !(KINDS | OUTLIVES_THREAD) != 0 {
        return Err(NtStatus::INVALID_PARAMETER);
    }
    let open = open_key_of(handle)?;
    let registry = &Session::current().registry;
    let place = registry.watch(&open, others, covers_subtree, filter & KINDS);
    drop(open);
    let watch = place.get().ok_or(NtStatus::UNSUCCESSFUL)?;
    let request = Request::new(target, &watch.completion, !is_asynchronous)?;
    let progress = watch.wait(&request);
    drop(place);
    match request.settle(Ok(progress), !is_asynchronous)? {
        _ if is_asynchronous => Ok(NtStatus::PENDING),
        NOTIFY_ENUM_DIR => DONE,
        status => Ok(status),
    }
}

pub(super) fn set_key(handle: Handle, _class: u32, _from: u64, _len: u32) -> Reply {
    key(handle)?;
    DONE
}

pub(super) fn flush_key(handle: Handle) -> Reply {
    if let Some(mount) = &open_key_of(handle)?.mount {
        mount.store()?;
    }
    DONE
}

pub(super) fn save_key(handle: Handle, file: Handle) -> Reply {
    let bytes = hive_of(&*key(handle)?)?;
    let object = Process::current().handles.get(file)?;
    let disk = object.expect::<File>()?.disk()?;
    rustix::fs::ftruncate(disk, 0).map_err(refused)?;
    let mut at = 0;
    while at < bytes.len() {
        at += rustix::io::pwrite(disk, &bytes[at..], at as u64).map_err(refused)?;
    }
    DONE
}

pub(super) fn save_key_extended(handle: Handle, file: Handle, _format: u32) -> Reply {
    save_key(handle, file)
}

pub(super) fn restore_key(handle: Handle, file: Handle, _flags: u32) -> Reply {
    let object = Process::current().handles.get(file)?;
    let path = object.expect::<File>()?.disk()?.path();
    let place = Session::current().volume.layers().actual(&path);
    let bytes = std::fs::read(place).map_err(|_| NtStatus::ACCESS_DENIED)?;
    Session::current().registry.restore(&key(handle)?, bytes)?;
    DONE
}

const NODE_LEN: u32 = 0x18;
const FULL_LEN: u32 = 0x2c;

fn key_record(class: u32, key: &Key) -> Result<Record, NtStatus> {
    let name = to_utf16_bytes(&key.name);
    let name_len = name.len() as u32;
    let written = key.written();
    let class_name = to_utf16_bytes(key.class());
    let class_len = class_name.len() as u32;
    Ok(match class {
        KEY_BASIC => Record::timed(written, &[0, name_len], name),
        KEY_NODE => {
            let mut tail = name;
            let class_at = if class_len == 0 {
                NO_CLASS
            } else {
                tail.resize(tail.len().next_multiple_of(4), 0);
                NODE_LEN + tail.len() as u32
            };
            tail.extend(class_name);
            Record::timed(written, &[0, class_at, class_len, name_len], tail)
        }
        KEY_NAME => {
            let path = to_utf16_bytes(&key.path);
            Record::new(&[path.len() as u32], path)
        }
        KEY_FULL | KEY_CACHED => {
            let subkeys = key.subkey_names()?;
            let longest_subkey = subkeys.iter().map(|name| utf16_len(name)).max();
            let values = key.values();
            let longest_name = values.iter().map(|value| utf16_len(&value.name)).max();
            let longest_data = values.iter().map(|value| value.data.len() as u32).max();
            let subkey_count = subkeys.len() as u32;
            let value_count = values.len() as u32;
            let longest_subkey = longest_subkey.unwrap_or(0);
            let longest_name = longest_name.unwrap_or(0);
            let longest_data = longest_data.unwrap_or(0);
            if class == KEY_FULL {
                let fields = [
                    0,
                    if class_len == 0 { NO_CLASS } else { FULL_LEN },
                    class_len,
                    subkey_count,
                    longest_subkey,
                    0,
                    value_count,
                    longest_name,
                    longest_data,
                ];
                Record::timed(written, &fields, class_name)
            } else {
                let fields = [
                    0,
                    subkey_count,
                    longest_subkey,
                    value_count,
                    longest_name,
                    longest_data,
                    name_len,
                ];
                Record::timed(written, &fields, Vec::new())
            }
        }
        KEY_HANDLE_TAGS => Record::new(&[0], Vec::new()),
        _ => return Err(NtStatus::INVALID_PARAMETER),
    })
}

pub(super) fn query_key(
    handle: Handle,
    class: u32,
    to: User<u8>,
    len: u32,
    returned: User<u32>,
) -> Reply {
    touch(to, len, returned)?;
    let key = key(handle)?;
    ask_drivers(Some(&key), "", KeyDeed::Query { class })?;
    key_record(class, &key)?.reply(to, len, returned)
}

pub(super) fn enumerate_key(
    handle: Handle,
    index: u32,
    class: u32,
    to: User<u8>,
    len: u32,
    returned: User<u32>,
) -> Reply {
    let parent = key(handle)?;
    touch(to, len, returned)?;
    ask_drivers(
        Some(&parent),
        "",
        KeyDeed::EnumerateKeys { class, room: len },
    )?;
    let name = parent
        .subkey_names()?
        .get(index as usize)
        .cloned()
        .ok_or(NtStatus::NO_MORE_ENTRIES)?;
    let child = parent.subkey(&name)?.ok_or(NtStatus::NO_MORE_ENTRIES)?;
    key_record(class, &child)?.reply(to, len, returned)
}

pub(super) fn query_several_values(
    handle: Handle,
    entries: User<[u64; 3]>,
    count: u32,
    to: User<u8>,
    len: User<u32>,
    required: User<u32>,
) -> Reply {
    let key = key(handle)?;
    let room = len.read()? as usize;
    let mut used = 0usize;
    for index in 0..count as usize {
        let entry = entries.at(index);
        let [name, ..] = entry.read()?;
        let value = key
            .value(&read_text(User::new(name))?)
            .ok_or(NtStatus::OBJECT_NAME_NOT_FOUND)?;
        let value = Process::current().nls.as_told(&key, value);
        let at = used.next_multiple_of(4);
        used = at + value.data.len();
        if used <= room {
            copy_out(to.address() + at as u64, &value.data)?;
            let sizes = value.data.len() as u64 | (at as u64) << 32;
            entry.write([name, sizes, value.kind.into()])?;
        }
    }
    len.write(used as u32)?;
    if let Some(required) = required.given() {
        required.write(used as u32)?;
    }
    if used > room {
        Err(NtStatus::BUFFER_OVERFLOW)
    } else {
        DONE
    }
}

pub(super) fn rename_key(handle: Handle, name: User<UnicodeString>) -> Reply {
    let name = read_text(name)?;
    if name.is_empty() || name.contains('\\') {
        return Err(NtStatus::INVALID_PARAMETER);
    }
    let key = key(handle)?;
    ask_drivers(Some(&key), &name, KeyDeed::Rename)?;
    Session::current().registry.rename(&key, &name)?;
    DONE
}

#[allow(clippy::too_many_arguments)]
pub(super) fn watch_several(
    handle: Handle,
    count: u32,
    others: User<ObjectAttributes>,
    event: Handle,
    routine: u64,
    context: u64,
    block: User<IoStatusBlock>,
    filter: u32,
    covers_subtree: Flag,
    to: u64,
    len: u32,
    is_asynchronous: Flag,
) -> Reply {
    let registry = &Session::current().registry;
    let others = (0..count as usize)
        .map(|index| {
            let name = Name::read(others.at(index))?;
            registry.open(root_key(&name)?.as_ref(), &name.path)
        })
        .collect::<Result<Vec<_>, _>>()?;
    let target = Target {
        event,
        routine,
        context,
        block,
        form: BlockForm::Own,
        to,
        len: len as usize,
    };
    watch_keys(
        handle,
        &others,
        target,
        filter,
        covers_subtree,
        is_asynchronous,
    )
}

pub(super) fn compact_keys(count: u32, handles: User<Handle>) -> Reply {
    for index in 0..count as usize {
        key(handles.at(index).read()?)?;
    }
    DONE
}

pub(super) fn compress_key(handle: Handle) -> Reply {
    key(handle)?;
    DONE
}

pub(super) fn lock_key(handle: Handle) -> Reply {
    key(handle)?;
    DONE
}

pub(super) fn count_open_keys(name: User<ObjectAttributes>, to: User<u32>) -> Reply {
    let name = Name::read(name)?;
    let session = Session::current();
    let key = session
        .registry
        .open(root_key(&name)?.as_ref(), &name.path)?;
    let is_below = |object: &Object| match object {
        Object::Key(other) => other
            .key
            .path
            .strip_prefix(&key.path)
            .is_some_and(|rest| rest.starts_with('\\')),
        _ => false,
    };
    let count = session
        .processes()
        .iter()
        .flat_map(|process| process.handles.list())
        .filter(|(_, object, ..)| is_below(object))
        .count();
    to.write(count as u32)?;
    DONE
}

fn target_path(name: &Name) -> Result<String, NtStatus> {
    Ok(match root_key(name)? {
        Some(root) => format!("{}\\{}", root.path, name.path),
        None => name.path.clone(),
    })
}

fn load_from(
    target: User<ObjectAttributes>,
    source: User<ObjectAttributes>,
    flags: u32,
) -> Result<Arc<Mount>, NtStatus> {
    const IS_OF_PROGRAM: u32 = 0x10;
    let path = target_path(&Name::read(target)?)?;
    let Location::Disk { path: file, .. } = locate(&Name::read(source)?)? else {
        return Err(NtStatus::OBJECT_NAME_NOT_FOUND);
    };
    let registry = &Session::current().registry;
    registry.load_file(&path, &file, flags & IS_OF_PROGRAM != 0)
}

pub(super) fn load_key(target: User<ObjectAttributes>, source: User<ObjectAttributes>) -> Reply {
    load_key_with_flags(target, source, 0)
}

pub(super) fn load_key_with_flags(
    target: User<ObjectAttributes>,
    source: User<ObjectAttributes>,
    flags: u32,
) -> Reply {
    load_from(target, source, flags)?;
    DONE
}

fn load_and_open(
    target: User<ObjectAttributes>,
    source: User<ObjectAttributes>,
    flags: u32,
    access: u32,
    root: User<Handle>,
) -> Reply {
    let mount = load_from(target, source, flags)?;
    if let Some(root) = root.given() {
        let key = mount.key().clone();
        let name = Name::absolute(key.path.clone());
        let open = OpenKey {
            key,
            transaction: None,
            mount: Some(mount),
            watch: WatchPlace::default(),
        };
        hand_out(root, open, access, &name)?;
    }
    DONE
}

#[allow(clippy::too_many_arguments)]
pub(super) fn load_key_extended(
    target: User<ObjectAttributes>,
    source: User<ObjectAttributes>,
    flags: u32,
    _trusted: Handle,
    _event: Handle,
    access: u32,
    root: User<Handle>,
    _block: u64,
) -> Reply {
    load_and_open(target, source, flags, access, root)
}

#[allow(clippy::too_many_arguments)]
pub(super) fn load_key_with_parameters(
    target: User<ObjectAttributes>,
    source: User<ObjectAttributes>,
    flags: u32,
    _parameters: u64,
    _parameter_count: u32,
    access: u32,
    root: User<Handle>,
    _reserved: u64,
) -> Reply {
    load_and_open(target, source, flags, access, root)
}

pub(super) fn unload_key(target: User<ObjectAttributes>) -> Reply {
    let name = Name::read(target)?;
    let registry = &Session::current().registry;
    let key = registry.open(root_key(&name)?.as_ref(), &name.path)?;
    registry.unload(&key)?;
    DONE
}

pub(super) fn unload_key_with_flags(target: User<ObjectAttributes>, _flags: u32) -> Reply {
    unload_key(target)
}

pub(super) fn unload_key_extended(target: User<ObjectAttributes>, event: Handle) -> Reply {
    unload_key(target)?;
    if !event.is_null() {
        let event = Process::current().handles.get(event)?;
        event.expect::<Event>()?.set()?;
    }
    DONE
}

pub(super) fn initialize(_flags: u32) -> Reply {
    DONE
}
