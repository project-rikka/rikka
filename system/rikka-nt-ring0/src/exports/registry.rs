use core::mem::size_of;
use core::ptr::{self, NonNull};

use rikka_nt_executive::Tag;

use super::system::invoke;
use super::text::{append, append_text};
use crate::attributes::Attributes;
use crate::attributes::attribute;
use crate::driver::{Driver, UnicodeString};
use crate::exports::zw;
use crate::keys::{self, OpenKey, Value};
use crate::memory;
use crate::status::{
    BUFFER_OVERFLOW, BUFFER_TOO_SMALL, INVALID_PARAMETER, NO_MEMORY, OBJECT_NAME_NOT_FOUND, SUCCESS,
};
use crate::text::Text;

const TAG: Tag = Tag(u32::from_le_bytes(*b"RegQ"));
const NO_MORE_ENTRIES: u32 = 0x8000_001a;
const TYPE_MISMATCH: u32 = 0xc000_0024;

const NAMES_KEY: u32 = attribute::IGNORES_CASE | attribute::IS_KERNEL_HANDLE;
const READS: u32 = 0x2_0019;
const FULL_VALUE: u32 = 1;
const FULL_VALUE_LEN: usize = 20;
const FIRST_ROOM: usize = 256;
const PATH_ROOM: usize = 1024;
const IS_HANDLE: u32 = 0x4000_0000;
const WRITES: u32 = 0x2_0006;

mod kind {
    pub(super) const NONE: u32 = 0;
    pub(super) const TEXT: u32 = 1;
    pub(super) const EXPANDED_TEXT: u32 = 2;
    pub(super) const TEXTS: u32 = 7;
}

fn open_below(root: u64, name: &UnicodeString, access: u32) -> Result<u64, u32> {
    let named = Attributes::named(name, NAMES_KEY).below(root);
    let mut handle = 0_u64;
    let arguments = [&raw mut handle as u64, access.into(), named.address()];
    match invoke(zw!("ZwOpenKey"), &arguments) {
        SUCCESS => Ok(handle),
        status => Err(status),
    }
}

fn close(handle: u64) {
    invoke(zw!("ZwClose"), &[handle]);
}

struct Block {
    place: NonNull<u8>,
    len: usize,
}

impl Block {
    fn new(len: usize) -> Result<Self, u32> {
        let place = memory::take(len, TAG).ok_or(NO_MEMORY)?;
        unsafe { place.write_bytes(0, len) };
        Ok(Self { place, len })
    }

    fn address(&self) -> u64 {
        self.place.as_ptr() as u64
    }

    fn half(&self, index: usize) -> u32 {
        unsafe { self.place.cast::<u32>().add(index).read() }
    }
}

impl Drop for Block {
    fn drop(&mut self) {
        unsafe { memory::give_back(self.place) };
    }
}

fn read_value(ask: impl Fn(&Block, *mut u32) -> u32) -> Result<Block, u32> {
    let mut len = FIRST_ROOM;
    loop {
        let block = Block::new(len + size_of::<u16>())?;
        let mut needed = 0_u32;
        match ask(&block, &raw mut needed) {
            SUCCESS => return Ok(block),
            BUFFER_OVERFLOW | BUFFER_TOO_SMALL if needed as usize > len => len = needed as usize,
            status => return Err(status),
        }
    }
}

pub(super) extern "win64" fn is_functionality_available(wanted: u32) -> u8 {
    const LIST: &str = r"\Registry\Machine\System\CurrentControlSet\Control\RtlFunctionality";
    let Some(mut path) = Text::new(LIST.len()) else {
        return 0;
    };
    path.add_plain(LIST);
    let Ok(list) = OpenKey::open(&path, READS) else {
        return 0;
    };
    let is_wanted = |value: Value| {
        value.kind == keys::kind::NUMBER && value.bytes() == wanted.to_le_bytes().as_slice()
    };
    list.values().any(is_wanted).into()
}

type Routine = unsafe extern "win64" fn(*const u16, u32, *const u8, u32, *mut u8, *mut u8) -> u32;

#[repr(C)]
pub(super) struct Query {
    routine: Option<Routine>,
    flags: u32,
    name: *mut u16,
    entry: *mut u8,
    default_kind: u32,
    default: *const u8,
    default_len: u32,
}

mod wish {
    pub(super) const SUBKEY: u32 = 1;
    pub(super) const TOP_KEY: u32 = 2;
    pub(super) const REQUIRED: u32 = 4;
    pub(super) const NO_VALUE: u32 = 8;
    pub(super) const NO_EXPAND: u32 = 0x10;
    pub(super) const DIRECT: u32 = 0x20;
    pub(super) const DELETE: u32 = 0x40;
    pub(super) const CHECKS_KIND: u32 = 0x100;
}

struct Found {
    name: *const u16,
    kind: u32,
    data: *const u8,
    len: u32,
}

unsafe fn put_directly(query: &Query, found: &Found) -> u32 {
    unsafe {
        if query.flags & wish::CHECKS_KIND != 0 && query.default_kind >> 24 != found.kind {
            return TYPE_MISMATCH;
        }
        if matches!(found.kind, kind::TEXT | kind::EXPANDED_TEXT) {
            let to = query.entry.cast::<UnicodeString>();
            let letters = found.data.cast::<u16>();
            let mut count = found.len as usize / 2;
            while count != 0 && letters.add(count - 1).read() == 0 {
                count -= 1;
            }
            if (*to).letters.is_null() {
                let Some(made) = memory::take((count + 1) * 2, TAG) else {
                    return NO_MEMORY;
                };
                (*to).letters = made.cast().as_ptr();
                (*to).room = (count as u16 + 1) * 2;
            }
            (*to).len = 0;
            if usize::from((*to).room) < (count + 1) * 2 {
                return BUFFER_TOO_SMALL;
            }
            ptr::copy_nonoverlapping(letters, (*to).letters, count);
            (*to).letters.add(count).write(0);
            (*to).len = count as u16 * 2;
            return SUCCESS;
        }
        let len = found.len as usize;
        if len <= size_of::<u32>() {
            ptr::copy_nonoverlapping(found.data, query.entry, len);
            return SUCCESS;
        }
        let room = query.entry.cast::<i32>();
        let given = room.read();
        if given < 0 {
            if given.unsigned_abs() as usize >= len {
                ptr::copy_nonoverlapping(found.data, query.entry, len);
                return SUCCESS;
            }
        } else if given as usize >= len + 2 * size_of::<u32>() {
            room.write(found.len as i32);
            room.add(1).cast::<u32>().write(found.kind);
            ptr::copy_nonoverlapping(found.data, query.entry.add(8), len);
            return SUCCESS;
        }
        BUFFER_TOO_SMALL
    }
}

unsafe fn tell(query: &Query, found: &Found, context: *mut u8) -> u32 {
    unsafe {
        if query.flags & wish::DIRECT != 0 {
            return put_directly(query, found);
        }
        let Some(routine) = query.routine else {
            return INVALID_PARAMETER;
        };
        let splits = found.kind == kind::TEXTS && query.flags & wish::NO_EXPAND == 0;
        if !splits {
            let Found {
                name,
                kind,
                data,
                len,
            } = *found;
            return routine(name, kind, data, len, context, query.entry);
        }
        let letters = found.data.cast::<u16>();
        let end = found.len as usize / 2;
        let mut at = 0;
        while at < end && letters.add(at).read() != 0 {
            let len = (at..end)
                .find(|&index| letters.add(index).read() == 0)
                .map_or(end - at, |index| index + 1 - at);
            let text = letters.add(at).cast();
            let bytes = len as u32 * 2;
            let status = routine(found.name, kind::TEXT, text, bytes, context, query.entry);
            if status != SUCCESS {
                return status;
            }
            at += len;
        }
        SUCCESS
    }
}

unsafe fn text_of(letters: *mut u16) -> UnicodeString {
    let mut text = UnicodeString::EMPTY;
    unsafe { super::text::begin_unicode(&raw mut text, letters) };
    text
}

unsafe fn answer(key: u64, query: &Query, context: *mut u8) -> u32 {
    unsafe {
        if query.flags & wish::NO_VALUE != 0 {
            let nothing = Found {
                name: ptr::null(),
                kind: kind::NONE,
                data: ptr::null(),
                len: 0,
            };
            return tell(query, &nothing, context);
        }
        if query.name.is_null() {
            return answer_all(key, query, context);
        }
        let name = text_of(query.name);
        let read = read_value(|block, needed| {
            invoke(
                zw!("ZwQueryValueKey"),
                &[
                    key,
                    &raw const name as u64,
                    FULL_VALUE.into(),
                    block.address(),
                    block.len as u64 - 2,
                    needed as u64,
                ],
            )
        });
        match read {
            Ok(block) => {
                let found = Found {
                    name: query.name,
                    kind: block.half(1),
                    data: block.place.as_ptr().add(block.half(2) as usize),
                    len: block.half(3),
                };
                let status = tell(query, &found, context);
                if query.flags & wish::DELETE != 0 && status == SUCCESS {
                    invoke(zw!("ZwDeleteValueKey"), &[key, &raw const name as u64]);
                }
                status
            }
            Err(OBJECT_NAME_NOT_FOUND) => answer_by_default(query, context),
            Err(status) => status,
        }
    }
}

unsafe fn answer_by_default(query: &Query, context: *mut u8) -> u32 {
    let kind = query.default_kind & 0xff_ffff;
    if kind == kind::NONE {
        return if query.flags & wish::REQUIRED != 0 {
            OBJECT_NAME_NOT_FOUND
        } else {
            SUCCESS
        };
    }
    let mut len = query.default_len;
    if len == 0 && matches!(kind, kind::TEXT | kind::EXPANDED_TEXT) {
        let text = unsafe { text_of(query.default.cast_mut().cast()) };
        len = u32::from(text.len) + 2;
    }
    let found = Found {
        name: query.name,
        kind,
        data: query.default,
        len,
    };
    let query = Query {
        flags: query.flags & !wish::CHECKS_KIND,
        ..*query
    };
    unsafe { tell(&query, &found, context) }
}

unsafe fn answer_all(key: u64, query: &Query, context: *mut u8) -> u32 {
    for index in 0.. {
        let read = read_value(|block, needed| {
            invoke(
                zw!("ZwEnumerateValueKey"),
                &[
                    key,
                    index,
                    FULL_VALUE.into(),
                    block.address(),
                    block.len as u64 - 2,
                    needed as u64,
                ],
            )
        });
        let block = match read {
            Ok(block) => block,
            Err(NO_MORE_ENTRIES) => break,
            Err(status) => return status,
        };
        unsafe {
            let start = block.place.as_ptr();
            let name_len = block.half(4) as usize;
            let Ok(name) = Block::new(name_len + 2) else {
                return NO_MEMORY;
            };
            ptr::copy_nonoverlapping(start.add(FULL_VALUE_LEN), name.place.as_ptr(), name_len);
            let found = Found {
                name: name.place.cast().as_ptr(),
                kind: block.half(1),
                data: start.add(block.half(2) as usize),
                len: block.half(3),
            };
            let status = tell(query, &found, context);
            if status != SUCCESS {
                return status;
            }
        }
    }
    SUCCESS
}

fn root_of(relative: u32) -> Option<&'static str> {
    const IS_OPTIONAL: u32 = 0x8000_0000;
    Some(match relative & !IS_OPTIONAL {
        0 => "",
        1 => "\\Registry\\Machine\\System\\CurrentControlSet\\Services\\",
        2 => "\\Registry\\Machine\\System\\CurrentControlSet\\Control\\",
        3 => "\\Registry\\Machine\\Software\\Microsoft\\Windows NT\\CurrentVersion\\",
        4 => "\\Registry\\Machine\\Hardware\\DeviceMap\\",
        5 => "\\Registry\\User\\.Default\\",
        _ => return None,
    })
}

struct Path {
    block: Block,
    text: UnicodeString,
}

impl Path {
    unsafe fn of(relative: u32, path: *const u16) -> Result<Self, u32> {
        let root = root_of(relative).ok_or(INVALID_PARAMETER)?;
        let mut whole = Self::new(PATH_ROOM)?;
        whole.add(root);
        match unsafe { append_text(&raw mut whole.text, path) } {
            SUCCESS => Ok(whole),
            status => Err(status),
        }
    }

    fn new(room: usize) -> Result<Self, u32> {
        let block = Block::new(room)?;
        let text = UnicodeString {
            len: 0,
            room: room as u16,
            letters: block.place.cast().as_ptr(),
        };
        Ok(Self { block, text })
    }

    fn add(&mut self, text: &str) {
        for letter in text.encode_utf16() {
            let at = usize::from(self.text.len / 2);
            if (at + 1) * 2 < self.block.len {
                unsafe { self.text.letters.add(at).write(letter) };
                self.text.len += 2;
            }
        }
    }
}

pub(super) unsafe extern "win64" fn query_values(
    relative: u32,
    path: *mut u16,
    queries: *const Query,
    context: *mut u8,
    _environment: *mut u8,
) -> u32 {
    let top = if relative & IS_HANDLE != 0 {
        Ok(path as u64)
    } else {
        let whole = unsafe { Path::of(relative, path) };
        whole.and_then(|whole| open_below(0, &whole.text, READS))
    };
    let top = match top {
        Ok(top) => top,
        Err(status) => return status,
    };
    let mut key = top;
    let mut status = SUCCESS;
    let mut at = queries;
    unsafe {
        loop {
            let query = &*at;
            let is_end =
                query.routine.is_none() && query.flags & (wish::DIRECT | wish::SUBKEY) == 0;
            if is_end {
                break;
            }
            if query.flags & (wish::TOP_KEY | wish::SUBKEY) != 0 && key != top {
                close(key);
                key = top;
            }
            if query.flags & wish::SUBKEY != 0 {
                match open_below(top, &text_of(query.name), READS) {
                    Ok(below) => {
                        key = below;
                        if query.routine.is_some() {
                            status = answer_all(key, query, context);
                        }
                    }
                    Err(OBJECT_NAME_NOT_FOUND) if query.flags & wish::REQUIRED == 0 => {}
                    Err(refused) => status = refused,
                }
            } else {
                status = answer(key, query, context);
            }
            if status != SUCCESS {
                break;
            }
            at = at.add(1);
        }
    }
    if key != top {
        close(key);
    }
    if relative & IS_HANDLE == 0 {
        close(top);
    }
    status
}

pub(super) unsafe extern "win64" fn open_driver_key(
    driver: *mut Driver,
    kind: u32,
    access: u32,
    _flags: u32,
    to: *mut u64,
) -> u32 {
    const PARAMETERS: u32 = 0;
    if kind != PARAMETERS || to.is_null() {
        return INVALID_PARAMETER;
    }
    let key = unsafe { Driver::key(driver) };
    let opened = Path::new(usize::from(key.len) + 64).and_then(|mut path| {
        unsafe { append(&raw mut path.text, &raw const key) };
        path.add("\\Parameters");
        open_below(0, &path.text, access)
    });
    match opened {
        Ok(handle) => {
            unsafe { to.write(handle) };
            SUCCESS
        }
        Err(status) => status,
    }
}

pub(super) unsafe extern "win64" fn driver_path(
    driver: *mut Driver,
    to: *mut UnicodeString,
) -> u32 {
    let path = unsafe { Driver::path(driver) };
    unsafe { super::text::duplicate(1, &raw const path, to) }
}

unsafe fn with_key(
    relative: u32,
    path: *const u16,
    access: u32,
    work: impl FnOnce(u64) -> u32,
) -> u32 {
    if relative & IS_HANDLE != 0 {
        return work(path as u64);
    }
    let whole = unsafe { Path::of(relative, path) };
    match whole.and_then(|whole| open_below(0, &whole.text, access)) {
        Ok(key) => {
            let status = work(key);
            close(key);
            status
        }
        Err(status) => status,
    }
}

pub(super) unsafe extern "win64" fn is_key_there(relative: u32, path: *const u16) -> u32 {
    unsafe { with_key(relative, path, READS, |_| SUCCESS) }
}

pub(super) unsafe extern "win64" fn write_value(
    relative: u32,
    path: *const u16,
    name: *mut u16,
    kind: u32,
    data: *const u8,
    len: u32,
) -> u32 {
    unsafe {
        let name = text_of(name);
        with_key(relative, path, WRITES, |key| {
            let name = (&raw const name) as u64;
            let given = [key, name, 0, kind.into(), data as u64, len.into()];
            invoke(zw!("ZwSetValueKey"), &given)
        })
    }
}

pub(super) unsafe extern "win64" fn delete_value(
    relative: u32,
    path: *const u16,
    name: *mut u16,
) -> u32 {
    unsafe {
        let name = text_of(name);
        with_key(relative, path, WRITES, |key| {
            invoke(zw!("ZwDeleteValueKey"), &[key, (&raw const name) as u64])
        })
    }
}

pub(super) unsafe extern "win64" fn create_key(relative: u32, path: *const u16) -> u32 {
    let whole = match unsafe { Path::of(relative, path) } {
        Ok(whole) => whole,
        Err(status) => return status,
    };
    let named = Attributes::named(&raw const whole.text, NAMES_KEY);
    let mut key = 0_u64;
    let given = [
        (&raw mut key) as u64,
        WRITES.into(),
        named.address(),
        0,
        0,
        0,
        0,
    ];
    let status = invoke(zw!("ZwCreateKey"), &given);
    if status == SUCCESS {
        close(key);
    }
    status
}
