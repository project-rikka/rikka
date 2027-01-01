use std::collections::HashMap;
use std::os::fd::IntoRawFd as _;

use rikka_nt_graphics::MappedMemory;
use rikka_nt_kernel::function_table;
use rikka_nt_kernel::subsystem::{DriverFunction, Protect, User, allocate, release};
use rikka_sync::Mutex;

use crate::context::group;
use crate::egl::host;
use crate::narrow::give;

pub(crate) fn commands() -> Vec<DriverFunction> {
    let commands = function_table! {
        glBufferStorage => store,
        glNamedBufferStorage => store_named,
        glNamedBufferStorageEXT => store_named,
        glDeleteBuffers => delete,
        glDeleteBuffersARB => delete,
        glGetBufferPointerv => mapped_pointer,
        glGetBufferPointervARB => mapped_pointer,
        glGetNamedBufferPointerv => mapped_pointer_named,
        glGetNamedBufferPointervEXT => mapped_pointer_named,
        glMapBuffer => map,
        glMapBufferARB => map,
        glMapBufferRange => map_range,
        glMapNamedBuffer => map_named,
        glMapNamedBufferEXT => map_named,
        glMapNamedBufferRange => map_named_range,
        glMapNamedBufferRangeEXT => map_named_range,
        glUnmapBuffer => unmap,
        glUnmapBufferARB => unmap,
        glUnmapNamedBuffer => unmap_named,
        glUnmapNamedBufferEXT => unmap_named,
        glFlushMappedBufferRange => flush,
        glFlushMappedNamedBufferRange => flush_named,
        glFlushMappedNamedBufferRangeEXT => flush_named,
    };
    commands.to_vec()
}

mod access {
    pub(super) const READS: u32 = 1 << 0;
    pub(super) const WRITES: u32 = 1 << 1;
    pub(super) const REPLACES_RANGE: u32 = 1 << 2;
    pub(super) const REPLACES_ALL: u32 = 1 << 3;
    pub(super) const FLUSHES_ITSELF: u32 = 1 << 4;
    pub(super) const DOES_NOT_WAIT: u32 = 1 << 5;
    pub(super) const LASTS: u32 = 1 << 6;
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
struct Key {
    group: u64,
    buffer: u32,
}

impl Key {
    fn new(buffer: u32) -> Self {
        Self {
            group: group(),
            buffer,
        }
    }
}

#[derive(Debug)]
struct Lasting {
    memory: MappedMemory,
    object: u32,
    len: u64,
    was_mapped: bool,
}

#[derive(Debug)]
struct Mapping {
    address: u32,
    copy: Option<Copy>,
}

#[derive(Debug, Default)]
struct Buffer {
    lasting: Option<Lasting>,
    mapping: Option<Mapping>,
}

#[derive(Debug)]
struct Copy {
    memory: usize,
    offset: u64,
    len: u64,
    access: u32,
}

static BUFFERS: Mutex<Option<HashMap<Key, Buffer>>> = Mutex::new(None);

impl Drop for Copy {
    fn drop(&mut self) {
        if let Err(status) = release(self.memory) {
            tracing::warn!(%status, "failed to free copy of buffer");
        }
    }
}

impl Copy {
    fn give_back(&self, buffer: u32, start: u64, len: u64) {
        if let Some(set) = host!("glNamedBufferSubData", fn(u32, u64, u64, u64)) {
            let from = self.memory as u64 + start;
            unsafe { set(buffer, self.offset + start, len, from) };
        }
    }
}

fn bound_to(target: u32) -> u32 {
    let query = match target {
        0x8892 => 0x8894,
        0x8893 => 0x8895,
        0x88eb => 0x88ed,
        0x88ec => 0x88ef,
        0x8a11 => 0x8a28,
        0x8c2a => 0x8c2a,
        0x8c8e => 0x8c8f,
        0x8f36 | 0x8f37 => target,
        0x8f3f => 0x8f43,
        0x90d2 => 0x90d3,
        0x90ee => 0x90ef,
        0x9192 => 0x9193,
        0x92c0 => 0x92c1,
        _ => return 0,
    };
    let mut buffer = 0;
    if let Some(get) = host!("glGetIntegerv", fn(u32, *mut u32)) {
        unsafe { get(query, &raw mut buffer) };
    }
    buffer
}

fn property(buffer: u32, name: u32) -> u64 {
    let mut value = 0;
    if let Some(get) = host!("glGetNamedBufferParameteri64v", fn(u32, u32, *mut u64)) {
        unsafe { get(buffer, name, &raw mut value) };
    }
    value
}

fn is_immutable(buffer: u32) -> bool {
    const IS_IMMUTABLE: u32 = 0x821f;
    property(buffer, IS_IMMUTABLE) != 0
}

fn object_of(memory: &MappedMemory) -> Option<u32> {
    const OPAQUE_FILE: u32 = 0x9586;
    let create = host!("glCreateMemoryObjectsEXT", fn(i32, *mut u32))?;
    let import = host!("glImportMemoryFdEXT", fn(u32, u64, u32, i32))?;
    let file = memory
        .file()
        .inspect_err(|error| tracing::warn!("failed to pass memory of buffer: {error}"))
        .ok()?;
    let mut object = 0;
    unsafe {
        create(1, &raw mut object);
        import(object, memory.allocated(), OPAQUE_FILE, file.into_raw_fd());
    }
    (object != 0).then_some(object)
}

fn delete_object(object: u32) {
    if let Some(delete) = host!("glDeleteMemoryObjectsEXT", fn(i32, *const u32)) {
        unsafe { delete(1, &raw const object) };
    }
}

fn lasting(buffer: u32, len: u64, contents: u64) -> Option<Lasting> {
    let attach = host!("glNamedBufferStorageMemEXT", fn(u32, u64, u32, u64))?;
    let memory = MappedMemory::new(len)?;
    let object = object_of(&memory)?;
    if contents != 0 {
        unsafe {
            std::ptr::copy_nonoverlapping(
                contents as *const u8,
                memory.address() as *mut u8,
                len as usize,
            );
        }
    }
    unsafe { attach(buffer, len, object, 0) };
    if !is_immutable(buffer) {
        delete_object(object);
        return None;
    }
    Some(Lasting {
        memory,
        object,
        len,
        was_mapped: false,
    })
}

fn store_named(buffer: u32, len: u32, contents: u64, flags: u32) {
    let is_valid = buffer != 0 && len != 0 && !is_immutable(buffer);
    if flags & access::LASTS != 0 && is_valid {
        if let Some(made) = lasting(buffer, len.into(), contents) {
            let made = Buffer {
                lasting: Some(made),
                mapping: None,
            };
            let key = Key::new(buffer);
            BUFFERS.lock().get_or_insert_default().insert(key, made);
            return;
        }
        tracing::warn!(len, "buffer stays out of reach while the program maps it");
    }
    if let Some(store) = host!("glNamedBufferStorage", fn(u32, u64, u64, u32)) {
        unsafe { store(buffer, len.into(), contents, flags) };
    }
}

fn store(target: u32, len: u32, contents: u64, flags: u32) {
    store_named(bound_to(target), len, contents, flags);
}

fn delete(count: i32, buffers: User<u32>) {
    let gone = buffers
        .given()
        .and_then(|buffers| buffers.read_all(count.max(0) as usize).ok())
        .unwrap_or_default();
    if let Some(delete) = host!("glDeleteBuffers", fn(i32, *const u32)) {
        unsafe { delete(gone.len() as i32, gone.as_ptr()) };
    }
    for buffer in gone {
        let known = BUFFERS
            .lock()
            .as_mut()
            .and_then(|all| all.remove(&Key::new(buffer)));
        if let Some(lasting) = known.and_then(|known| known.lasting) {
            delete_object(lasting.object);
        }
    }
}

pub(crate) fn forget_group(group: u64) {
    if let Some(all) = BUFFERS.lock().as_mut() {
        all.retain(|key, _| key.group != group);
    }
}

impl Lasting {
    fn map(&mut self, offset: u64, len: u64, access: u32) -> Option<Mapping> {
        if offset + len > self.len {
            return None;
        }
        if std::mem::replace(&mut self.was_mapped, true)
            && access & access::DOES_NOT_WAIT == 0
            && let Some(finish) = host!("glFinish", fn())
        {
            unsafe { finish() };
        }
        Some(Mapping {
            address: (self.memory.address() + offset) as u32,
            copy: None,
        })
    }
}

fn copied(buffer: u32, offset: u64, len: u64, access: u32) -> Option<Mapping> {
    let room = allocate((len as usize).max(1), Protect::READ_WRITE)
        .inspect_err(|status| tracing::warn!(%status, len, "no room to map buffer"))
        .ok()?;
    let memory = room.start;
    let replaces = access::REPLACES_RANGE | access::REPLACES_ALL;
    let is_replaced = access & replaces != 0 && access & access::READS == 0;
    if !is_replaced && let Some(get) = host!("glGetNamedBufferSubData", fn(u32, u64, u64, u64)) {
        unsafe { get(buffer, offset, len, memory as u64) };
    }
    Some(Mapping {
        address: memory as u32,
        copy: Some(Copy {
            memory,
            offset,
            len,
            access,
        }),
    })
}

fn map_named_range(buffer: u32, offset: u32, len: u32, access: u32) -> u32 {
    let (offset, len) = (offset.into(), len.into());
    let mut all = BUFFERS.lock();
    let known = all
        .get_or_insert_default()
        .entry(Key::new(buffer))
        .or_default();
    known.mapping = match &mut known.lasting {
        Some(lasting) => lasting.map(offset, len, access),
        None => copied(buffer, offset, len, access),
    };
    known.mapping.as_ref().map_or(0, |mapping| mapping.address)
}

fn map_named(buffer: u32, access: u32) -> u32 {
    const SIZE: u32 = 0x8764;
    const READ_ONLY: u32 = 0x88b8;
    const WRITE_ONLY: u32 = 0x88b9;
    let access = match access {
        READ_ONLY => access::READS,
        WRITE_ONLY => access::WRITES,
        _ => access::READS | access::WRITES,
    };
    map_named_range(buffer, 0, property(buffer, SIZE) as u32, access)
}

fn map(target: u32, access: u32) -> u32 {
    map_named(bound_to(target), access)
}

fn map_range(target: u32, offset: u32, len: u32, access: u32) -> u32 {
    map_named_range(bound_to(target), offset, len, access)
}

fn unmap_named(buffer: u32) -> u32 {
    let key = Key::new(buffer);
    let mut all = BUFFERS.lock();
    let Some(all) = all.as_mut() else {
        return 0;
    };
    let Some(mapping) = all.get_mut(&key).and_then(|known| known.mapping.take()) else {
        return 0;
    };
    if let Some(copy) = mapping.copy {
        all.remove(&key);
        if copy.access & access::WRITES != 0 && copy.access & access::FLUSHES_ITSELF == 0 {
            copy.give_back(buffer, 0, copy.len);
        }
    }
    1
}

fn unmap(target: u32) -> u32 {
    unmap_named(bound_to(target))
}

fn with_mapping<T>(buffer: u32, see: impl FnOnce(&Mapping) -> T) -> Option<T> {
    let all = BUFFERS.lock();
    let known = all.as_ref()?.get(&Key::new(buffer))?;
    known.mapping.as_ref().map(see)
}

fn flush_named(buffer: u32, start: u32, len: u32) {
    with_mapping(buffer, |mapping| {
        if let Some(copy) = &mapping.copy {
            copy.give_back(buffer, start.into(), len.into());
        }
    });
}

fn flush(target: u32, start: u32, len: u32) {
    flush_named(bound_to(target), start, len);
}

fn mapped_pointer_named(buffer: u32, _name: u32, to: User<u32>) {
    let address = with_mapping(buffer, |mapping| mapping.address);
    give(to, address.unwrap_or_default().into());
}

fn mapped_pointer(target: u32, name: u32, to: User<u32>) {
    mapped_pointer_named(bound_to(target), name, to);
}
