use std::sync::Arc;

use rikka_nt_abi::{Handle, NtStatus};

use super::arguments::{DONE, Reply};
use super::fields::Fields;
use super::room;
use super::thread::thread_of;
use crate::access::right;
use crate::cpu::User;
use crate::descriptor::{Parts, part};
use crate::drivers::{self, Subject};
use crate::files::{FileKind, SECURITY, attribute, set_attribute};
use crate::objects::Object;
use crate::process::Process;
use crate::registry::Key;
use crate::security::{Identity, Sid, Token, port_folder_access};
use crate::session::Session;
use crate::shielding::allowed;

const CLOSE_SOURCE: u32 = 1;
const NO_WRITE_UP: u32 = 1;
const NO_READ_UP: u32 = 2;
const SAME_ACCESS: u32 = 2;
const SAME_ATTRIBUTES: u32 = 4;
const INHERIT: u32 = 2;

const BASIC: u32 = 0;
const NAME: u32 = 1;
const TYPE: u32 = 2;
const HANDLE_FLAGS: u32 = 4;

pub(super) fn resolve(handle: Handle) -> Result<Arc<Object>, NtStatus> {
    match handle {
        Handle::CURRENT_PROCESS => Ok(Arc::new(Object::Process(Process::current_shared()))),
        Handle::CURRENT_THREAD => thread_of(handle).map(|thread| Arc::new(Object::Thread(thread))),
        handle => Process::current().handles.get(handle),
    }
}

pub(super) fn process_of(handle: Handle) -> Result<Arc<Process>, NtStatus> {
    if handle == Handle::CURRENT_PROCESS {
        return Ok(Process::current_shared());
    }
    match &*Process::current().handles.get(handle)? {
        Object::Process(process) => Ok(process.clone()),
        _ => Err(NtStatus::OBJECT_TYPE_MISMATCH),
    }
}

pub(super) fn expect_rights(handle: Handle, rights: u32) -> Result<(), NtStatus> {
    if matches!(handle, Handle::CURRENT_PROCESS | Handle::CURRENT_THREAD) {
        return Ok(());
    }
    let (granted, _) = Process::current().handles.grant(handle)?;
    if granted & rights == rights {
        Ok(())
    } else {
        Err(NtStatus::ACCESS_DENIED)
    }
}

pub(super) fn process_for(handle: Handle, rights: u32) -> Result<Arc<Process>, NtStatus> {
    let process = process_of(handle)?;
    expect_rights(handle, rights)?;
    Ok(process)
}

pub(super) fn duplicate(
    source_process: Handle,
    source: Handle,
    target_process: Handle,
    target: User<Handle>,
    access: u32,
    attributes: u32,
    options: u32,
) -> Reply {
    const ALL_ACCESS: u32 = 0x1f_ffff;
    let from = process_for(source_process, right::PROCESS_COPY_HANDLES)?;
    let is_pseudo = matches!(source, Handle::CURRENT_PROCESS | Handle::CURRENT_THREAD);
    let (object, own_access, is_inherited) = if is_pseudo && from.is_current() {
        (resolve(source)?, ALL_ACCESS, false)
    } else if source == Handle::CURRENT_PROCESS {
        (Arc::new(Object::Process(from.clone())), ALL_ACCESS, false)
    } else {
        let (own_access, is_inherited) = from.handles.grant(source)?;
        (from.handles.get(source)?, own_access, is_inherited)
    };
    let copy = || {
        let to = process_for(target_process, right::PROCESS_COPY_HANDLES)?;
        let access = if options & SAME_ACCESS != 0 {
            own_access
        } else {
            if let Object::Section(section) = &*object {
                let token = Process::current().token();
                let identity = token.expect::<Token>()?.identity();
                section.allows(&identity, own_access, access)?;
            }
            if object.mapping().granted(access) & !own_access == 0 {
                access
            } else {
                allowed(&object, access)?
            }
        };
        let is_inherited = if options & SAME_ATTRIBUTES != 0 {
            is_inherited
        } else {
            attributes & INHERIT != 0
        };
        let owners = [from.id(), to.id()];
        let access = match &*object {
            Object::Process(process) => {
                drivers::handle_duplicated(Subject::Process(process), access, owners)
            }
            Object::Thread(thread) => {
                drivers::handle_duplicated(Subject::Thread(thread.id()), access, owners)
            }
            _ => access,
        };
        let copy = to.handles.insert(object.clone(), access, is_inherited);
        if let Some(target) = target.given() {
            target.write(copy)?;
        }
        DONE
    };
    let copied = if target_process.is_null() {
        DONE
    } else {
        copy()
    };
    if options & CLOSE_SOURCE != 0 {
        from.handles.close(source)?;
    }
    copied
}

pub(super) fn compare(first: Handle, second: Handle) -> Reply {
    const NOT_SAME_OBJECT: NtStatus = NtStatus(0xc000_01ac);
    let is_same = match (&*resolve(first)?, &*resolve(second)?) {
        (Object::Process(first), Object::Process(second)) => Arc::ptr_eq(first, second),
        (Object::Thread(first), Object::Thread(second)) => Arc::ptr_eq(first, second),
        (first, second) => std::ptr::eq(first, second),
    };
    if is_same { DONE } else { Err(NOT_SAME_OBJECT) }
}

pub(super) fn named(to: User<u8>, header_len: u64, text: &str) -> Fields {
    let units: Vec<u16> = text.encode_utf16().chain([0]).collect();
    let len = units.len() as u16 * 2;
    let string = if text.is_empty() {
        Fields::default().short(0).short(0).word(0)
    } else {
        Fields::default()
            .short(len - 2)
            .short(len)
            .word(to.address() + header_len)
    };
    let header = (16..header_len)
        .step_by(8)
        .fold(string, |fields, _| fields.word(0));
    if text.is_empty() {
        header
    } else {
        units.into_iter().fold(header, Fields::short)
    }
}

pub(super) fn query(
    handle: Handle,
    class: u32,
    to: User<u8>,
    len: u32,
    returned: User<u32>,
) -> Reply {
    let alignment = if class == HANDLE_FLAGS { 1 } else { 4 };
    room::touch(to, len.into(), alignment)?;
    room::touch_len(returned)?;
    let object = resolve(handle)?;
    let handles = &Process::current().handles;
    let fields = match class {
        BASIC => {
            let (access, is_inherited) = handles.grant(handle).unwrap_or((0x1f_ffff, false));
            let is_protected = handles.is_protected(handle).unwrap_or(false);
            let mut fields = Fields::default()
                .half(if is_inherited { INHERIT } else { 0 } | u32::from(is_protected))
                .half(access)
                .half(1)
                .half(Arc::strong_count(&object) as u32);
            for _ in 0..10 {
                fields = fields.half(0);
            }
            fields
        }
        NAME => {
            const HEADER_LEN: u32 = 16;
            let name = named(to, HEADER_LEN.into(), &object.name());
            if matches!(&*object, Object::File(_)) && len >= HEADER_LEN {
                return name.reply_as_far(to, len, returned);
            }
            name
        }
        TYPE => named(to, 0x68, object.kind_name()),
        HANDLE_FLAGS => {
            let (_, is_inherited) = handles.grant(handle)?;
            let is_protected = handles.is_protected(handle)?;
            Fields::default()
                .byte(is_inherited.into())
                .byte(is_protected.into())
        }
        class => {
            tracing::warn!(class, "unknown object information");
            return Err(NtStatus::INVALID_INFO_CLASS);
        }
    };
    fields.reply(to, len, returned)
}

fn security_of(object: &Object) -> Result<Parts, NtStatus> {
    let kept = match object {
        Object::File(file) => file.disk().ok().filter(|disk| !disk.is_link()),
        _ => None,
    };
    let kept = kept.and_then(|disk| attribute(disk, SECURITY));
    if let Some(parts) = kept.as_deref().and_then(Parts::decode) {
        return Ok(parts);
    }
    if let Object::File(file) = object
        && let Ok(disk) = file.disk()
        && let Some(installed) = Session::current().volume.layers().descriptor(&disk.path())
        && let Some(parts) = Parts::decode(&installed)
    {
        return Ok(parts);
    }
    if let Object::Key(open) = object
        && let Some(kept) = open.key.security()
        && let Some(parts) = Parts::decode(&kept)
    {
        return Ok(parts);
    }
    if let Object::Directory(directory) = object
        && directory.holds_ports()
    {
        let owner = Sid::administrators();
        return Ok(Parts::usual(&owner, &Sid::system(), port_folder_access()));
    }
    let told = |identity: &Identity| {
        Parts::usual(
            &identity.owner,
            &identity.primary_group,
            identity.default_access.clone(),
        )
    };
    let labelled = |token: &Token, policy: u32| {
        let identity = token.identity();
        match identity.integrity_label() {
            Some(label) => told(&identity).with_label(label, policy),
            None => told(&identity),
        }
    };
    let of_process = |process: &Process| {
        let token = process.token();
        Ok(labelled(token.expect::<Token>()?, NO_WRITE_UP | NO_READ_UP))
    };
    match object {
        Object::Process(process) => of_process(process),
        Object::Thread(thread) => match Session::current().process(thread.client.process as u32) {
            Some(process) => of_process(&process),
            None => of_process(Process::current()),
        },
        Object::Token(token) => Ok(labelled(token, NO_WRITE_UP)),
        _ => Ok(told(
            &Process::current().token().expect::<Token>()?.identity(),
        )),
    }
}

pub(super) fn query_security(
    handle: Handle,
    wanted: u32,
    to: User<u8>,
    len: u32,
    needed: User<u32>,
) -> Reply {
    needed.write(needed.read()?)?;
    room::touch(to, len.into(), 4)?;
    let descriptor = security_of(&*resolve(handle)?)?.encode(wanted);
    needed.write(descriptor.len() as u32)?;
    if (len as usize) < descriptor.len() {
        return Err(NtStatus::BUFFER_TOO_SMALL);
    }
    to.write_all(&descriptor)?;
    DONE
}

pub(super) fn set_security(handle: Handle, changed: u32, descriptor: User<u8>) -> Reply {
    let object = resolve(handle)?;
    let given = Parts::read(descriptor)?;
    if changed & part::TRUST != 0
        && let Some(trust) = given.trust()
    {
        let caller = Process::current().acting_token();
        if !caller.expect::<Token>()?.identity().trust.reaches(trust) {
            return Err(NtStatus::ACCESS_DENIED);
        }
    }
    match &*object {
        Object::File(file) => {
            if let Ok(disk) = file.disk()
                && !disk.is_link()
                && matches!(disk.kind(), FileKind::Data | FileKind::Directory)
            {
                let mut parts = security_of(&object)?;
                parts.change(given, changed);
                set_attribute(disk, SECURITY, &parts.encode(u32::MAX))?;
            }
        }
        Object::Key(open) => secure_key(&object, &open.key, given, changed)?,
        _ => {}
    }
    DONE
}

fn secure_key(object: &Object, key: &Key, given: Parts, changed: u32) -> Result<(), NtStatus> {
    let mut parts = security_of(object)?;
    parts.change(given, changed);
    let registry = &Session::current().registry;
    registry.set_security(key, parts.encode(u32::MAX))
}

pub(super) fn secure_new(handle: Handle, descriptor: User<u8>) -> Reply {
    set_security(handle, Parts::read(descriptor)?.present(), descriptor)
}

pub(super) fn set(handle: Handle, class: u32, from: User<u8>, _len: u32) -> Reply {
    if class != HANDLE_FLAGS {
        return Err(NtStatus::INVALID_INFO_CLASS);
    }
    let [is_inherited, is_protected] = from.cast::<[u8; 2]>().read()?;
    Process::current()
        .handles
        .set_flags(handle, is_inherited != 0, is_protected != 0)?;
    DONE
}
