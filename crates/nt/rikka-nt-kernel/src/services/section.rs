use std::os::fd::AsFd;
use std::sync::atomic::Ordering;

use rikka_nt_abi::memory::{
    ALLOCATION_GRANULARITY, MEM_PRESERVE_PLACEHOLDER, MEM_REPLACE_PLACEHOLDER, MEM_TOP_DOWN,
    PAGE_SIZE,
};
use rikka_nt_abi::{Handle, NtStatus, ObjectAttributes};
use rikka_nt_image::Machine;

use super::arguments::{DONE, Reply};
use super::birth::status_of;
use super::fields::Fields;
use super::object::process_for;
use super::room;
use super::sync::{create, open};
use crate::access::{Descriptor, right};
use crate::cpu::User;
use crate::debugging;
use crate::drivers::{self, FileDeed};
use crate::files::{Disk, File, refused};
use crate::images::LoadedImage;
use crate::memory::{Access, Bounds, Kind, Placement, Protect, Query};
use crate::objects::{Backing, Name, Object, Section, SectionContents};
use crate::process::Process;
use crate::session::Session;
use crate::shielding::expect_library;

const BASIC: u32 = 0;
const IMAGE: u32 = 1;
const RELOCATION: u32 = 2;
const SEC_IMAGE: u32 = 0x0100_0000;
const SEC_RESERVE: u32 = 0x0400_0000;
const SEC_COMMIT: u32 = 0x0800_0000;
const MAPPED_FILE_SIZE_ZERO: NtStatus = NtStatus(0xc000_011e);
const KNOWS_WIDE: u8 = 1 << 0;
const IS_PURE: u8 = 1 << 1;
const PREFERS_NARROW: u8 = 1 << 5;
const DYNAMICALLY_RELOCATED: u8 = 1 << 2;

fn section_of_file(
    file: &Disk,
    kind: u32,
    len: u64,
    protect: Protect,
) -> Result<Section, NtStatus> {
    if kind & SEC_IMAGE != 0 {
        return match Session::current().images.open(&file.path()) {
            Ok(image) => Ok(Section::new(SectionContents::Image(image))),
            Err(error) => {
                tracing::debug!("not an image: {error}");
                Err(status_of(&error, &file.path()))
            }
        };
    }
    if !file.is_seekable() {
        return Err(NtStatus::INVALID_FILE_FOR_SECTION);
    }
    let present = file.attributes()?.len;
    let len = match len {
        0 if present == 0 => return Err(MAPPED_FILE_SIZE_ZERO),
        0 => present,
        len if len > present && protect.allows(Access::Write) => {
            rustix::fs::ftruncate(file, len).map_err(refused)?;
            len
        }
        len if len > present => return Err(NtStatus::SECTION_TOO_BIG),
        len => len,
    };
    let file = file
        .as_fd()
        .try_clone_to_owned()
        .map_err(|_| NtStatus::INSUFFICIENT_RESOURCES)?;
    Ok(Section::new(SectionContents::Data {
        file: file.into(),
        len: len.into(),
    }))
}

pub(super) fn create_section(
    handle: User<Handle>,
    access: u32,
    attributes: User<ObjectAttributes>,
    maximum_size: User<u64>,
    protect: u32,
    kind: u32,
    file: Handle,
) -> Reply {
    let protect = Protect::new(protect)?;
    let security = Descriptor::of_new(attributes)?;
    let len = match maximum_size.given() {
        Some(len) => len.read()?,
        None => 0,
    };
    if !file.is_null() {
        let handles = &Process::current().handles;
        let object = handles.get(file)?;
        let (granted, _) = handles.grant(file)?;
        let file = object.expect::<File>()?;
        let needed = protect.file_access();
        if granted & needed != needed {
            return Err(NtStatus::ACCESS_DENIED);
        }
        let protection = protect.bits();
        drivers::file_used(file, FileDeed::Map { protection })?;
        let section = section_of_file(file.disk()?, kind, len, protect)?;
        let section = section.with_access(security);
        return create(handle, access, attributes, |_| Ok(Object::Section(section)));
    }
    if len == 0 {
        return Err(NtStatus::INVALID_PARAMETER_4);
    }
    let backing = if kind & SEC_RESERVE != 0 {
        Backing::Reserved
    } else {
        Backing::Committed
    };
    create(handle, access, attributes, |_| {
        let section = Section::of_memory(len, backing)?;
        Ok(Object::Section(section.with_access(security)))
    })
}

#[allow(clippy::too_many_arguments)]
pub(super) fn create_section_extended(
    handle: User<Handle>,
    access: u32,
    attributes: User<ObjectAttributes>,
    maximum_size: User<u64>,
    protect: u32,
    kind: u32,
    file: Handle,
    _parameters: u64,
    _parameter_count: u32,
) -> Reply {
    create_section(
        handle,
        access,
        attributes,
        maximum_size,
        protect,
        kind,
        file,
    )
}

pub(super) fn extend_section(section: Handle, len: User<u64>) -> Reply {
    let object = Process::current().handles.get(section)?;
    let known = object.expect::<Section>()?.extend(len.read()?)?;
    len.write(known)?;
    DONE
}

pub(super) fn open_section(
    handle: User<Handle>,
    access: u32,
    attributes: User<ObjectAttributes>,
) -> Reply {
    let name = Name::read(attributes)?;
    Session::current().themes.prepare_for(&name.path);
    open(handle, access, attributes, |object| {
        matches!(object, Object::Section(_))
    })
}

#[allow(clippy::too_many_arguments)]
pub(super) fn map_view(
    section: Handle,
    process: Handle,
    base: User<u64>,
    zero_bits: u64,
    commit: u64,
    offset: User<u64>,
    size: User<u64>,
    _inherit: u32,
    kind: u32,
    protect: u32,
) -> Reply {
    let object = Process::current().handles.get(section)?;
    let is_image = matches!(
        object.expect::<Section>()?.contents(),
        SectionContents::Image(_)
    );
    let bounds = Bounds {
        is_wide: is_image && zero_bits == 0 && offset.given().is_none(),
        ..Bounds::up_to(super::memory::highest_for(zero_bits)?)
    };
    map_within(
        section,
        process,
        base,
        offset,
        size,
        Wanted {
            kind,
            protect,
            commit: commit as usize,
            bounds,
        },
    )
}

#[allow(clippy::too_many_arguments)]
pub(super) fn map_view_extended(
    section: Handle,
    process: Handle,
    base: User<u64>,
    offset: User<u64>,
    size: User<u64>,
    kind: u32,
    protect: u32,
    parameters: User<[u64; 2]>,
    parameter_count: u32,
) -> Reply {
    let bounds = super::memory::bounds_wanted(parameters, parameter_count)?;
    map_within(
        section,
        process,
        base,
        offset,
        size,
        Wanted {
            kind,
            protect,
            commit: 0,
            bounds,
        },
    )
}

#[derive(Clone, Copy)]
struct Wanted {
    kind: u32,
    protect: u32,
    commit: usize,
    bounds: Bounds,
}

fn map_within(
    section: Handle,
    process: Handle,
    base: User<u64>,
    offset: User<u64>,
    size: User<u64>,
    wanted: Wanted,
) -> Reply {
    let target = process_for(process, right::PROCESS_CHANGE_MEMORY)?;
    let object = Process::current().handles.get(section)?;
    object.expect::<Section>()?;
    let Wanted {
        kind,
        commit,
        bounds,
        ..
    } = wanted;
    let protect = Protect::new(wanted.protect)?;
    let address = base.read()? as usize;
    let replaces = kind & MEM_REPLACE_PLACEHOLDER != 0;
    let granularity = if replaces {
        PAGE_SIZE
    } else {
        ALLOCATION_GRANULARITY
    };
    let start = match offset.given() {
        Some(offset) => offset.read()? & !(granularity as u64 - 1),
        None => 0,
    };
    let len = size.read()? as usize;
    let placement = match address {
        0 => Placement::Anywhere {
            bounds,
            top_down: kind & MEM_TOP_DOWN != 0,
        },
        at if replaces => Placement::Replace(at),
        at => Placement::At(at),
    };
    let image = match object.expect::<Section>()?.contents() {
        SectionContents::Image(image) if target.is_current() => Some(image.clone()),
        _ => None,
    };
    if let Some(image) = &image {
        expect_library(image.path())?;
    }
    let is_foreign = image.as_ref().is_some_and(|image| {
        let is_pure = image.managed().is_some_and(|managed| managed.is_pure);
        let headers = image.headers();
        let needs_narrow = headers.machine == Machine::X86 && headers.contains_code() && !is_pure;
        needs_narrow && target.narrow.is_none()
    });
    let range = target.within(move |process| {
        let section = object.expect::<Section>()?;
        section.map_committing(&process.memory, placement, start, len, commit, protect)
    })?;
    base.write(range.start as u64)?;
    size.write(range.len() as u64)?;
    if let Some(offset) = offset.given() {
        offset.write(start)?;
    }
    if let Some(image) = image {
        debugging::tell_loaded(range.start as u64, &image);
        drivers::image_mapped(image.path(), range.start as u64, range.len() as u64);
    }
    if is_foreign {
        return Ok(NtStatus::IMAGE_MACHINE_TYPE_MISMATCH);
    }
    DONE
}

pub(super) fn unmap_view(process: Handle, address: u64) -> Reply {
    unmap_view_extended(process, address, 0)
}

pub(super) fn unmap_view_extended(process: Handle, address: u64, flags: u32) -> Reply {
    let keeps_room = flags & MEM_PRESERVE_PLACEHOLDER != 0;
    let process = process_for(process, right::PROCESS_CHANGE_MEMORY)?;
    let is_image = matches!(
        process.memory.query(address as usize),
        Query::Used {
            kind: Kind::Image,
            ..
        }
    );
    let unmapped =
        process.within(move |process| process.memory.unmap(address as usize, keeps_room))?;
    if is_image && process.is_current() {
        debugging::tell_unloaded(unmapped.start as u64);
    }
    DONE
}

pub(super) fn image_information(image: &LoadedImage) -> Fields {
    let headers = image.headers();
    let mut flags = 0;
    if headers.wants_dynamic_base() && headers.machine == Machine::X64 {
        flags |= DYNAMICALLY_RELOCATED;
    }
    if let Some(managed) = image.managed() {
        let known = [
            (managed.knows_wide(), KNOWS_WIDE),
            (managed.is_pure, IS_PURE),
            (managed.prefers_narrow, PREFERS_NARROW),
        ];
        let known = known.into_iter().filter(|(is_set, _)| *is_set);
        flags |= known.fold(0, |all, (_, flag)| all | flag);
    }
    Fields::default()
        .word(headers.preferred_base + u64::from(headers.entry_point))
        .half(0)
        .word(headers.stack_reserve)
        .word(headers.stack_commit)
        .half(headers.subsystem.code().into())
        .short(headers.subsystem_version.1)
        .short(headers.subsystem_version.0)
        .short(headers.os_version.0)
        .short(headers.os_version.1)
        .short(headers.characteristics)
        .short(headers.dll_characteristics)
        .short(headers.machine.code())
        .byte(headers.contains_code().into())
        .byte(flags)
        .half(headers.loader_flags)
        .half(headers.image_size)
        .half(headers.checksum)
}

pub(super) fn query_section(
    section: Handle,
    class: u32,
    to: User<u8>,
    len: u64,
    returned: User<u64>,
) -> Reply {
    const NOT_AN_IMAGE: NtStatus = NtStatus(0xc000_0049);
    room::touch(to, len, 4)?;
    if let Some(returned) = returned.given() {
        returned.write(returned.read()?)?;
    }
    let object = Process::current().handles.get(section)?;
    let section = object.expect::<Section>()?;
    let fields = match (class, section.contents()) {
        (BASIC, SectionContents::Image(image)) => Fields::default()
            .word(0)
            .half(SEC_IMAGE)
            .word(image.headers().mapped_size() as u64),
        (BASIC, SectionContents::Data { len, .. }) => Fields::default()
            .word(0)
            .half(match section.backing() {
                Backing::Committed => SEC_COMMIT,
                Backing::Reserved => SEC_RESERVE,
            })
            .word(len.load(Ordering::Acquire)),
        (IMAGE, SectionContents::Image(image)) => image_information(image),
        (RELOCATION, SectionContents::Image(_)) => Fields::default().word(0),
        (IMAGE | RELOCATION, SectionContents::Data { .. }) => return Err(NOT_AN_IMAGE),
        _ => return Err(NtStatus::INVALID_INFO_CLASS),
    };
    fields.reply_wide(to, len, returned)
}
