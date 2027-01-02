mod control;
mod folders;
mod information;
mod mailslot;
mod transfer;
mod volume;

use std::any::Any;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::Ordering;

use rikka_nt_abi::{Handle, IoStatusBlock, NtStatus, ObjectAttributes, UnicodeString};
use rustix::fs::{Mode, OFlags};

use super::arguments::{Flag, Reply};
use crate::access::Mapping;
use crate::cpu::User;
use crate::devices::{self, Opening, pipe};
use crate::drivers::{self, FileWish};
use crate::files::streams::Named;
use crate::files::{
    self, CREATE, CREATED, File, Location, OPEN, OPENED, OVERWRITE_IF, Wish, entries, locate,
    refused, right,
};
use crate::io::{BlockForm, Progress, Request, Target};
use crate::objects::{Event, Name, Object};
use crate::process::Process;
use crate::session::Session;
use crate::thread::current_thread_id;

pub(super) use control::control;
pub(super) use folders::{
    query_directory, query_directory_extended, watch_folder, watch_folder_extended,
};
pub(super) use information::{
    query_attributes, query_by_name, query_extended_attributes, query_full_attributes,
    query_information, set_extended_attributes, set_information,
};
pub(super) use mailslot::create_mailslot;
pub(super) use transfer::{
    begin_read, begin_write, copy_chunk, fill_pages, read_file, read_pages, store_pages,
    write_file, write_pages,
};
pub(super) use volume::{query_volume, set_volume};

const OPEN_BY_NUMBER: u32 = 0x0000_2000;
const DELETE_ON_CLOSE: u32 = 0x0000_1000;
const MODE_OPTIONS: u32 = 0x0000_103e;

const AT_END: i64 = -1;
const AT_POSITION: i64 = -2;

const FILE_ALL_ACCESS: u32 = 0x001f_01ff;
const BLOCK_LEN: u64 = 4096;
const PIPE_QUOTA: u32 = 0x1000;
const SECTOR_LEN: u32 = 512;

fn finish(block: User<IoStatusBlock>, status: NtStatus, information: u64) -> Reply {
    block.write(IoStatusBlock {
        status,
        padding: 0,
        information,
    })?;
    if status.is_success() {
        Ok(status)
    } else {
        Err(status)
    }
}

fn signal(event: Handle) -> Result<(), NtStatus> {
    if !event.is_null() {
        file_object(event)?.expect::<Event>()?.set()?;
    }
    Ok(())
}

fn perform(
    file: &File,
    target: Target,
    operation: impl FnOnce(&Arc<Request>) -> Result<Progress, NtStatus>,
) -> Reply {
    let request = Request::new(target, &file.completion, file.is_synchronous())?;
    let progress = operation(&request);
    request.settle(progress, file.is_synchronous())
}

fn file_object(handle: Handle) -> Result<Arc<Object>, NtStatus> {
    Process::current().handles.get(handle)
}

fn path_by_number(attributes: User<ObjectAttributes>) -> Result<PathBuf, NtStatus> {
    const NUMBER_LEN: u16 = 8;
    let name = User::<UnicodeString>::new(attributes.read()?.object_name).read()?;
    if name.length < NUMBER_LEN {
        return Err(NtStatus::INVALID_PARAMETER);
    }
    let number = User::<u64>::new(name.buffer).read()?;
    let known = Session::current().numbers.find(number);
    known.ok_or(NtStatus::INVALID_PARAMETER)
}

fn open_null(access: u32, options: u32) -> Result<(File, u64), NtStatus> {
    let path = Path::new("/dev/null");
    let file =
        rustix::fs::open(path, OFlags::RDWR | OFlags::CLOEXEC, Mode::empty()).map_err(refused)?;
    Ok((File::new(file, path.to_owned(), access, options), OPENED))
}

#[allow(clippy::too_many_arguments)]
fn open_named(
    handle: User<Handle>,
    access: u32,
    attributes: User<ObjectAttributes>,
    block: User<IoStatusBlock>,
    disposition: u32,
    options: u32,
    sharing: u32,
    flags: u32,
    attributes_given: Vec<(String, Vec<u8>)>,
) -> Reply {
    if options & OPEN_BY_NUMBER != 0 {
        let path = path_by_number(attributes)?;
        let wish = Wish {
            access,
            disposition,
            options,
            sharing,
            flags,
            wants_directory: false,
        };
        let (file, information) = files::open(&path, &Named::Contents, &wish)?;
        let object = Arc::new(Object::File(file));
        let handles = &Process::current().handles;
        handle.write(handles.insert(object, access, false))?;
        return finish(block, NtStatus::SUCCESS, information);
    }
    let name = Name::read(attributes)?;
    let opening = Opening {
        access: Mapping::FILE.granted(access),
        sharing,
        disposition,
        options,
        attributes: attributes_given,
    };
    let give = |file: File, information: u64| {
        let handles = &Process::current().handles;
        let object = Arc::new(Object::File(file));
        handle.write(handles.insert(object, access, name.is_inherited()))?;
        finish(block, NtStatus::SUCCESS, information)
    };
    if let Some(Object::File(folder)) = name.root.as_deref()
        && let Some(device) = folder.device()
    {
        let below = name.path.trim_start_matches('\\').to_ascii_lowercase();
        let device = device.open(&below, &opening)?;
        return give(File::on_device(device, access, options), OPENED);
    }
    let opened = match locate(&name)? {
        Location::Disk {
            path,
            named,
            wants_directory,
        } => {
            let wish = Wish {
                access,
                disposition,
                options,
                sharing,
                flags,
                wants_directory,
            };
            let known = drivers::file_asked(
                &path,
                FileWish {
                    access,
                    sharing,
                    disposition,
                    options,
                    attributes: flags,
                },
            )?;
            let opened = files::open(&path, &named, &wish);
            match &opened {
                Ok((file, _)) => file.known_to_filters.store(known, Ordering::Release),
                Err(_) if known != 0 => drivers::file_closed(known),
                Err(_) => {}
            }
            opened
        }
        Location::Null => open_null(access, options),
        Location::Device(device) => devices::open(&device, &opening)
            .map(|device| (File::on_device(device, access, options), OPENED))
            .inspect_err(|status| tracing::debug!(device, %status, "device does not open")),
    };
    let (file, information) =
        opened.inspect_err(|status| tracing::trace!(path = name.path, %status, "not opened"))?;
    tracing::trace!(path = name.path, "opened");
    if options & DELETE_ON_CLOSE != 0 {
        file.disk()?.delete_on_close(true);
    }
    give(file, information)
}

fn extended_attributes(from: User<u8>, len: u32) -> Result<Vec<(String, Vec<u8>)>, NtStatus> {
    const NAME_AT: usize = 8;
    const LIST_IS_BROKEN: NtStatus = NtStatus(0x8000_0014);
    let mut found = Vec::new();
    if from.is_null() || len == 0 {
        return Ok(found);
    }
    let bytes = from.read_all(len as usize)?;
    let mut rest = bytes.as_slice();
    loop {
        let &[n0, n1, n2, n3, _, name_len, v0, v1, ..] = rest else {
            return Err(LIST_IS_BROKEN);
        };
        let next = u32::from_le_bytes([n0, n1, n2, n3]) as usize;
        let value_at = NAME_AT + usize::from(name_len) + 1;
        let value_end = value_at + usize::from(u16::from_le_bytes([v0, v1]));
        let part = |range: std::ops::Range<usize>| rest.get(range).ok_or(LIST_IS_BROKEN);
        found.push((
            String::from_utf8_lossy(part(NAME_AT..value_at - 1)?).into_owned(),
            part(value_at..value_end)?.to_vec(),
        ));
        if next == 0 {
            return Ok(found);
        }
        rest = rest.get(next..).ok_or(LIST_IS_BROKEN)?;
    }
}

#[allow(clippy::too_many_arguments)]
pub(in crate::services) fn create_file(
    handle: User<Handle>,
    access: u32,
    attributes: User<ObjectAttributes>,
    block: User<IoStatusBlock>,
    _allocation: User<u64>,
    flags: u32,
    sharing: u32,
    disposition: u32,
    options: u32,
    extended: User<u8>,
    extended_len: u32,
) -> Reply {
    if disposition > OVERWRITE_IF {
        return Err(NtStatus::INVALID_PARAMETER);
    }
    open_named(
        handle,
        access,
        attributes,
        block,
        disposition,
        options,
        sharing,
        flags,
        extended_attributes(extended, extended_len)?,
    )
}

pub(in crate::services) fn open_file(
    handle: User<Handle>,
    access: u32,
    attributes: User<ObjectAttributes>,
    block: User<IoStatusBlock>,
    sharing: u32,
    options: u32,
) -> Reply {
    open_named(
        handle,
        access,
        attributes,
        block,
        OPEN,
        options,
        sharing,
        0,
        Vec::new(),
    )
}

pub(in crate::services) fn cancel(handle: Handle, block: User<IoStatusBlock>) -> Reply {
    let object = file_object(handle)?;
    let own = current_thread_id();
    let file = object.expect::<File>()?;
    file.completion.cancel(|request| request.is_of_thread(own));
    finish(block, NtStatus::SUCCESS, 0)
}

pub(in crate::services) fn cancel_extended(
    handle: Handle,
    wanted: User<IoStatusBlock>,
    block: User<IoStatusBlock>,
) -> Reply {
    let object = file_object(handle)?;
    let file = object.expect::<File>()?;
    let was_any = file
        .completion
        .cancel(|request| wanted.is_null() || request.block() == wanted.address());
    if was_any {
        finish(block, NtStatus::SUCCESS, 0)
    } else {
        finish(block, NtStatus::NOT_FOUND, 0)
    }
}

#[allow(clippy::too_many_arguments)]
pub(in crate::services) fn lock(
    handle: Handle,
    event: Handle,
    routine: u64,
    context: u64,
    block: User<IoStatusBlock>,
    offset: User<u64>,
    len: User<u64>,
    key: u32,
    Flag(fails_at_once): Flag,
    Flag(is_exclusive): Flag,
) -> Reply {
    let object = file_object(handle)?;
    let file = object.expect::<File>()?;
    let disk = file.disk()?;
    let (start, len) = (offset.read()?, len.read()?);
    let target = Target {
        event,
        routine,
        context,
        block,
        form: BlockForm::Wrapped,
        to: 0,
        len: 0,
    };
    perform(file, target, |request| match disk.opened() {
        Some(opened) => opened.lock(start, len, key, is_exclusive, !fails_at_once, request),
        None => Ok(Progress::Moved(0)),
    })
}

pub(in crate::services) fn unlock(
    handle: Handle,
    block: User<IoStatusBlock>,
    offset: User<u64>,
    len: User<u64>,
    key: u32,
) -> Reply {
    let object = file_object(handle)?;
    let disk = object.expect::<File>()?.disk()?;
    if let Some(opened) = disk.opened() {
        opened.unlock(offset.read()?, len.read()?, key)?;
    }
    finish(block, NtStatus::SUCCESS, 0)
}

#[allow(clippy::too_many_arguments)]
pub(in crate::services) fn create_pipe(
    handle: User<Handle>,
    access: u32,
    attributes: User<ObjectAttributes>,
    block: User<IoStatusBlock>,
    sharing: u32,
    disposition: u32,
    options: u32,
    has_messages: u32,
    reads_messages: u32,
    does_not_wait: u32,
    instance_limit: u32,
    input_quota: u32,
    output_quota: u32,
    _timeout: User<i64>,
) -> Reply {
    const SHARES_READ: u32 = 1;
    const SHARES_WRITE: u32 = 2;
    let name = Name::read(attributes)?;
    let path = match name.root.as_deref() {
        Some(_) if name.path.is_empty() => String::new(),
        Some(Object::File(folder)) => {
            let folder = folder.device().ok_or(NtStatus::OBJECT_TYPE_MISMATCH)?;
            let folder = (&**folder as &dyn Any).downcast_ref::<pipe::PipeFolder>();
            let folder = folder.ok_or(NtStatus::OBJECT_TYPE_MISMATCH)?;
            folder.path_of(&name.path)
        }
        Some(_) => return Err(NtStatus::OBJECT_TYPE_MISMATCH),
        None => match locate(&name)? {
            Location::Device(device) => {
                let below = |prefix: &str| {
                    let head = device.get(..prefix.len())?;
                    let is_it = head.eq_ignore_ascii_case(prefix);
                    is_it.then(|| device[prefix.len()..].to_owned())
                };
                let rest = ["\\??\\pipe\\", "\\device\\namedpipe\\"];
                let rest = rest.into_iter().find_map(below);
                rest.ok_or(NtStatus::OBJECT_NAME_INVALID)?
            }
            _ => return Err(NtStatus::OBJECT_NAME_INVALID),
        },
    };
    let settings = pipe::Settings {
        name: path.clone(),
        has_messages: has_messages & 1 != 0,
        reads_messages: reads_messages & 1 != 0,
        does_not_wait: does_not_wait & 1 != 0,
        directions: match sharing & (SHARES_READ | SHARES_WRITE) {
            SHARES_READ => 1,
            SHARES_WRITE => 0,
            _ => 2,
        },
        instance_limit,
        input_quota: input_quota.max(PIPE_QUOTA) as usize,
        output_quota: output_quota.max(PIPE_QUOTA) as usize,
    };
    let (may_create, may_open) = (disposition != OPEN, disposition != CREATE);
    const USES_DATA: u32 = right::READ_DATA
        | right::WRITE_DATA
        | right::GENERIC_READ
        | right::GENERIC_WRITE
        | right::GENERIC_ALL;
    let purpose = if access & USES_DATA != 0 {
        pipe::Purpose::Connections
    } else {
        pipe::Purpose::Name
    };
    let (device, is_new) = pipe::create(&path, settings, purpose, may_create, may_open)?;
    let file = File::on_device(device, access, options);
    let handles = &Process::current().handles;
    let object = Arc::new(Object::File(file));
    handle.write(handles.insert(object, access, name.is_inherited()))?;
    let information = if is_new { CREATED } else { OPENED };
    finish(block, NtStatus::SUCCESS, information)
}

pub(in crate::services) fn flush_extended(
    handle: Handle,
    _flags: u32,
    _parameters: u64,
    _len: u32,
    block: User<IoStatusBlock>,
) -> Reply {
    flush(handle, block)
}

pub(in crate::services) fn delete(name: User<ObjectAttributes>) -> Reply {
    match locate(&Name::read(name)?)? {
        Location::Disk { path, .. } if Session::current().volume.layers().is_directory(&path) => {
            entries::remove_folder(&path)
        }
        Location::Disk { path, .. } => entries::remove_file(&path),
        _ => return Err(NtStatus::OBJECT_NAME_NOT_FOUND),
    }
    .map_err(refused)?;
    Ok(NtStatus::SUCCESS)
}

pub(in crate::services) fn cancel_of_thread(
    thread: Handle,
    _wanted: User<IoStatusBlock>,
    block: User<IoStatusBlock>,
) -> Reply {
    let id = super::thread::thread_of(thread)?.id();
    let files = Process::current().handles.list();
    let was_any = files.iter().any(|(_, object, ..)| {
        let file = object.expect::<File>();
        file.is_ok_and(|file| file.completion.cancel(|request| request.is_of_thread(id)))
    });
    let status = if was_any {
        NtStatus::SUCCESS
    } else {
        NtStatus::NOT_FOUND
    };
    finish(block, status, 0)
}

pub(in crate::services) fn flush(handle: Handle, block: User<IoStatusBlock>) -> Reply {
    let object = file_object(handle)?;
    flush_contents(object.expect::<File>()?)?;
    finish(block, NtStatus::SUCCESS, 0)
}

pub(in crate::services) fn flush_contents(file: &File) -> Result<(), NtStatus> {
    match file.disk() {
        Ok(disk) if disk.is_seekable() => rustix::fs::fdatasync(disk).map_err(refused),
        _ => Ok(()),
    }
}
