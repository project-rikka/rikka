use std::sync::Arc;

use rikka_nt_abi::{Handle, NtStatus, ObjectAttributes, UnicodeString};

use super::arguments::{DONE, Flag, Reply};
use super::fields::Fields;
use super::sync::{create, open};
use crate::cpu::User;
use crate::objects::{Directory, Name, Object, read_text};
use crate::process::Process;
use crate::session::Session;

pub(super) fn create_directory(
    handle: User<Handle>,
    access: u32,
    attributes: User<ObjectAttributes>,
) -> Reply {
    create_directory_extended(handle, access, attributes, Handle::NULL, 0)
}

pub(super) fn create_directory_extended(
    handle: User<Handle>,
    access: u32,
    attributes: User<ObjectAttributes>,
    shadow: Handle,
    _flags: u32,
) -> Reply {
    let shadow = (!shadow.is_null())
        .then(|| Process::current().handles.get(shadow))
        .transpose()?;
    if let Some(shadow) = &shadow {
        shadow.expect::<Directory>()?;
    }
    create(handle, access, attributes, |path| {
        Ok(Object::Directory(Directory::over(shadow, path)))
    })
}

pub(super) fn open_directory(
    handle: User<Handle>,
    access: u32,
    attributes: User<ObjectAttributes>,
) -> Reply {
    open(handle, access, attributes, |object| {
        matches!(object, Object::Directory(_))
    })
}

pub(super) fn query_directory(
    handle: Handle,
    to: User<u8>,
    len: u32,
    Flag(is_single): Flag,
    Flag(restarts): Flag,
    context: User<u32>,
    returned: User<u32>,
) -> Reply {
    const ENTRY_LEN: usize = 32;
    let object = Process::current().handles.get(handle)?;
    let entries = object.expect::<Directory>()?.list();
    let first = if restarts {
        0
    } else {
        context.read()? as usize
    };
    let mut count = 0;
    let mut text_len = 0;
    for (name, kind) in entries.iter().skip(first) {
        let more = (name.len() + kind.len() + 2) * 2;
        if (count + 2) * ENTRY_LEN + text_len + more > len as usize {
            break;
        }
        count += 1;
        text_len += more;
        if is_single {
            break;
        }
    }
    if count == 0 {
        return if first >= entries.len() {
            if len as usize >= ENTRY_LEN {
                to.write_all(&[0; ENTRY_LEN])?;
            }
            Ok(NtStatus::NO_MORE_ENTRIES)
        } else {
            Err(NtStatus::BUFFER_TOO_SMALL)
        };
    }
    let mut fields = Fields::default();
    let mut texts: Vec<u16> = Vec::new();
    let texts_at = to.address() + ((count + 1) * ENTRY_LEN) as u64;
    for (name, kind) in &entries[first..first + count] {
        for text in [name, kind] {
            fields = fields
                .short(text.len() as u16 * 2)
                .short(text.len() as u16 * 2 + 2)
                .word(texts_at + texts.len() as u64 * 2);
            texts.extend(text);
            texts.push(0);
        }
    }
    let fields = texts
        .into_iter()
        .fold(fields.until((count + 1) * ENTRY_LEN), Fields::short);
    context.write((first + count) as u32)?;
    fields.reply(to, len, returned)?;
    Ok(if first + count < entries.len() {
        NtStatus::MORE_ENTRIES
    } else {
        NtStatus::SUCCESS
    })
}

pub(super) fn create_symbolic_link(
    handle: User<Handle>,
    access: u32,
    attributes: User<ObjectAttributes>,
    target: User<UnicodeString>,
) -> Reply {
    let target = read_text(target)?;
    create(handle, access, attributes, |_| {
        Ok(Object::SymbolicLink(target))
    })
}

pub(super) fn open_symbolic_link(
    handle: User<Handle>,
    access: u32,
    attributes: User<ObjectAttributes>,
) -> Reply {
    open(handle, access, attributes, |object| {
        matches!(object, Object::SymbolicLink(_))
    })
}

pub(super) fn query_symbolic_link(
    link: Handle,
    to: User<UnicodeString>,
    returned: User<u32>,
) -> Reply {
    let object = Process::current().handles.get(link)?;
    let Object::SymbolicLink(target) = &*object else {
        return Err(NtStatus::OBJECT_TYPE_MISMATCH);
    };
    let units: Vec<u16> = target.encode_utf16().collect();
    let len = units.len() * 2;
    let mut string = to.read()?;
    if let Some(returned) = returned.given() {
        returned.write(len as u32 + 2)?;
    }
    if usize::from(string.maximum_length) < len {
        return Err(NtStatus::BUFFER_TOO_SMALL);
    }
    let has_room = usize::from(string.maximum_length) >= len + size_of::<u16>();
    User::new(string.buffer).write_all(&units)?;
    if has_room {
        User::<u16>::new(string.buffer).at(units.len()).write(0)?;
    }
    let first = units.split(|unit| *unit == 0).next().unwrap_or_default();
    string.length = first.len() as u16 * 2;
    to.write(string)?;
    DONE
}

pub(super) fn make_temporary(handle: Handle) -> Reply {
    let object = Process::current().handles.get(handle)?;
    Session::current().namespace.set_permanent(&object, false);
    DONE
}

pub(super) fn make_permanent(handle: Handle) -> Reply {
    let object = Process::current().handles.get(handle)?;
    Session::current().namespace.set_permanent(&object, true);
    DONE
}

const PRIVATE: &str = "\\Sessions\\1\\BaseNamedObjects\\Private";

fn boundary_name(descriptor: User<u8>) -> Result<Name, NtStatus> {
    const LEN_LIMIT: u32 = 0x1_0000;
    let [_, _, len, _] = descriptor.cast::<[u32; 4]>().read()?;
    let bytes = descriptor.read_all(len.min(LEN_LIMIT) as usize)?;
    let text = bytes.iter().fold(String::new(), |mut text, byte| {
        text.push_str(&format!("{byte:02x}"));
        text
    });
    Ok(Name::absolute(format!("{PRIVATE}-{text}")))
}

pub(super) fn create_private(
    handle: User<Handle>,
    access: u32,
    _attributes: User<ObjectAttributes>,
    boundary: User<u8>,
) -> Reply {
    let name = boundary_name(boundary)?;
    let (object, is_new) = Session::current()
        .namespace
        .create(&name, |path| Ok(Object::Directory(Directory::new(path))))?;
    if !is_new {
        return Err(NtStatus::OBJECT_NAME_COLLISION);
    }
    handle.write(Process::current().handles.insert(object, access, false))?;
    DONE
}

pub(super) fn open_private(
    handle: User<Handle>,
    access: u32,
    _attributes: User<ObjectAttributes>,
    boundary: User<u8>,
) -> Reply {
    let object = Session::current()
        .namespace
        .open(&boundary_name(boundary)?)
        .map_err(|status| match status {
            NtStatus::OBJECT_NAME_NOT_FOUND => NtStatus::OBJECT_PATH_NOT_FOUND,
            status => status,
        })?;
    handle.write(Process::current().handles.insert(object, access, false))?;
    DONE
}

pub(super) fn delete_private(handle: Handle) -> Reply {
    let object: Arc<Object> = Process::current().handles.get(handle)?;
    Session::current().namespace.remove(&object);
    DONE
}
