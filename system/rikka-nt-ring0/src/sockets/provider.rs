use core::cell::UnsafeCell;
use core::mem::{MaybeUninit, transmute};
use core::ptr::{self, NonNull};
use core::sync::atomic::{AtomicU32, AtomicU64, Ordering};

use rikka_nt_executive::Tag;
use rikka_nt_ring0_abi::{SOCKETS_ATTACH_AT, SOCKETS_DETACH_AT, SOCKETS_REGISTER_AT};

use super::line::{Job, Line, Opening, Wish, finish};
use super::socket::Socket;
use super::{AddressOf, Events, Role, event};
use crate::exports::{Descriptor, descriptor_len};
use crate::io::{self, Irp};
use crate::status::{
    BUFFER_TOO_SMALL, INSUFFICIENT_RESOURCES, INVALID_DEVICE_REQUEST, INVALID_PARAMETER,
    NOT_SUPPORTED, PENDING, SUCCESS,
};
use crate::{memory, object, thread};

const TAG: Tag = Tag(u32::from_le_bytes(*b"SoCl"));
const PRIORITY: i8 = 10;
const VERSION: u16 = 0x0100;

const INTERNET: u16 = 2;
const STREAM: u16 = 1;
const TCP: u32 = 6;

mod role {
    pub(super) const MASK: u32 = 0xf;
    pub(super) const BASIC: u32 = 0;
    pub(super) const LISTENER: u32 = 1;
    pub(super) const CONNECTION: u32 = 2;
}

mod question {
    pub(super) const TRANSPORTS: u32 = 2;
    pub(super) const TRANSPORTS_CHANGE: u32 = 3;
    pub(super) const KEEP_DESCRIPTOR: u32 = 4;
    pub(super) const RELEASE_DESCRIPTOR: u32 = 5;
    pub(super) const EVENTS_OF_ALL: u32 = 7;
}

#[derive(Clone, Copy)]
#[repr(C)]
struct Guid([u32; 4]);

static INTERFACE: Guid = Guid([0x2227_e803, 0x11d4_8d8b, 0x9000_adab, 0x099e_7127]);

#[repr(C)]
struct ModuleId {
    len: u16,
    kind: u32,
    id: Guid,
}

static MODULE: ModuleId = ModuleId {
    len: size_of::<ModuleId>() as u16,
    kind: 1,
    id: Guid([0x5249_4b4b, 0x4b4f_4153, 0x5453_5445, 0x0000_0001]),
};

static VERSIONS: [u16; 2] = [VERSION; 2];

#[repr(C)]
pub(crate) struct Instance {
    version: u16,
    len: u16,
    interface: *const Guid,
    module: *const ModuleId,
    number: u32,
    versions: *const [u16; 2],
}

#[repr(C)]
struct Characteristics {
    version: u16,
    len: u16,
    attach: u64,
    detach: u64,
    clean_up: unsafe extern "win64" fn(NonNull<Client>),
    instance: Instance,
}

impl Characteristics {
    fn led_by(code: u64) -> Self {
        Self {
            version: 0,
            len: size_of::<Self>() as u16,
            attach: code + SOCKETS_ATTACH_AT,
            detach: code + SOCKETS_DETACH_AT,
            clean_up,
            instance: Instance {
                version: 0,
                len: size_of::<Instance>() as u16,
                interface: &raw const INTERFACE,
                module: &raw const MODULE,
                number: 0,
                versions: &raw const VERSIONS,
            },
        }
    }
}

#[repr(C)]
pub(crate) struct Dispatch {
    version: u16,
    reserved: u16,
    functions: [*const (); 6],
}

unsafe impl Sync for Dispatch {}

static DISPATCH: Dispatch = Dispatch {
    version: VERSION,
    reserved: 0,
    functions: [
        open as *const (),
        open_connected as *const (),
        control as *const (),
        find_addresses as *const (),
        free_addresses as *const (),
        find_name as *const (),
    ],
};

pub(crate) struct Client {
    mask: AtomicU32,
    changes: Line,
}

struct Kept<T>(UnsafeCell<MaybeUninit<T>>);

unsafe impl<T> Sync for Kept<T> {}

static OPENINGS: Kept<Line> = Kept(UnsafeCell::new(MaybeUninit::uninit()));
static CHARACTERISTICS: Kept<Characteristics> = Kept(UnsafeCell::new(MaybeUninit::uninit()));
static REGISTERED: AtomicU64 = AtomicU64::new(0);

fn openings() -> *mut Line {
    OPENINGS.0.get().cast()
}

pub(crate) unsafe fn offer(code: u64) -> Result<(), u32> {
    type Register =
        unsafe extern "win64" fn(*const Characteristics, *mut u8, *mut AtomicU64) -> u32;
    unsafe {
        Line::begin(openings());
        let opener = thread::create(follow_openings, ptr::null_mut(), PRIORITY);
        object::dereference(opener.ok_or(INSUFFICIENT_RESOURCES)?.cast());
        let characteristics = CHARACTERISTICS.0.get().cast::<Characteristics>();
        characteristics.write(Characteristics::led_by(code));
        let register = transmute::<u64, Register>(code + SOCKETS_REGISTER_AT);
        match register(
            characteristics,
            ptr::null_mut(),
            (&raw const REGISTERED).cast_mut(),
        ) {
            SUCCESS => Ok(()),
            status => Err(status),
        }
    }
}

unsafe extern "win64" fn follow_openings(_: *mut u8) {
    unsafe {
        loop {
            let Some(job) = Line::take(openings()) else {
                Line::wait(openings());
                continue;
            };
            let result = match &job.as_ref().wish {
                Wish::Open(opening) => Socket::open(opening),
                _ => Err(INVALID_DEVICE_REQUEST),
            };
            Job::finish(job, result);
        }
    }
}

pub(crate) unsafe extern "win64" fn attach(
    _binding: u64,
    _context: *mut u8,
    _client: *const Instance,
    _client_context: u64,
    _client_dispatch: *const u8,
    context: *mut *mut Client,
    dispatch: *mut *const Dispatch,
) -> u32 {
    let Some(made) = memory::take(size_of::<Client>(), TAG) else {
        return INSUFFICIENT_RESOURCES;
    };
    let client = made.cast::<Client>();
    unsafe {
        let place = client.as_ptr();
        (&raw mut (*place).mask).write(AtomicU32::new(0));
        Line::begin(&raw mut (*place).changes);
        context.write(client.as_ptr());
        dispatch.write(&raw const DISPATCH);
    }
    SUCCESS
}

pub(crate) unsafe extern "win64" fn detach(client: *mut Client) -> u32 {
    unsafe { Line::refuse_all(&raw mut (*client).changes) };
    SUCCESS
}

unsafe extern "win64" fn clean_up(client: NonNull<Client>) {
    unsafe { memory::give_back(client.cast()) };
}

unsafe fn order(irp: *mut Irp, line: *mut Line, wish: Result<Wish, u32>) -> u32 {
    if irp.is_null() {
        return INVALID_PARAMETER;
    }
    unsafe {
        io::enter(irp);
        let job = wish.and_then(|wish| Job::new(irp, wish).ok_or(INSUFFICIENT_RESOURCES));
        match job {
            Ok(job) => {
                Line::add(line, job);
                PENDING
            }
            Err(status) => {
                finish(irp, Err(status));
                status
            }
        }
    }
}

unsafe extern "win64" fn open(
    client: *const Client,
    family: u16,
    kind: u16,
    protocol: u32,
    flags: u32,
    context: u64,
    events: Events,
    _process: *mut u8,
    _thread: *mut u8,
    _descriptor: *const u8,
    irp: *mut Irp,
) -> u32 {
    let role = match flags & role::MASK {
        role::BASIC => Ok(Role::Basic),
        role::LISTENER => Ok(Role::Listener),
        role::CONNECTION => Ok(Role::Connection),
        _ => Err(NOT_SUPPORTED),
    };
    let opening = role.map(|role| Opening {
        role,
        family,
        kind,
        protocol,
        context,
        events,
        mask: unsafe { (*client).mask.load(Ordering::Acquire) },
        local: None,
        remote: None,
    });
    unsafe { order(irp, openings(), opening.map(Wish::Open)) }
}

unsafe extern "win64" fn open_connected(
    client: *const Client,
    kind: u16,
    protocol: u32,
    local: *const u8,
    remote: *const u8,
    _flags: u32,
    context: u64,
    events: Events,
    _process: *mut u8,
    _thread: *mut u8,
    _descriptor: *const u8,
    irp: *mut Irp,
) -> u32 {
    unsafe {
        let (local, remote) = (AddressOf::read(local), AddressOf::read(remote));
        let opening = remote.ok_or(INVALID_PARAMETER).map(|remote| Opening {
            role: Role::Connection,
            family: u16::from_le_bytes([remote.bytes[0], remote.bytes[1]]),
            kind,
            protocol,
            context,
            events,
            mask: (*client).mask.load(Ordering::Acquire),
            local,
            remote: Some(remote),
        });
        order(irp, openings(), opening.map(Wish::Open))
    }
}

unsafe fn keep_descriptor([from, from_len]: [u64; 2], [to, room]: [u64; 2]) -> Result<u64, u32> {
    const PLACE_LEN: u64 = size_of::<u64>() as u64;
    if from == 0 || from_len < PLACE_LEN {
        return Err(INVALID_PARAMETER);
    }
    if to == 0 || room < PLACE_LEN {
        return Err(BUFFER_TOO_SMALL);
    }
    unsafe {
        let descriptor = (from as *const *const Descriptor).read();
        let len = descriptor_len(descriptor) as usize;
        let kept = memory::take(len, TAG).ok_or(INSUFFICIENT_RESOURCES)?;
        ptr::copy_nonoverlapping(descriptor.cast::<u8>(), kept.as_ptr(), len);
        (to as *mut *mut u8).write(kept.as_ptr());
    }
    Ok(PLACE_LEN)
}

unsafe fn tell_transports([to, room]: [u64; 2]) -> Result<u64, u32> {
    #[repr(C)]
    struct Transport {
        version: u16,
        kind: u16,
        protocol: u32,
        family: u16,
        provider: Guid,
    }
    let transports = [INTERNET, AddressOf::INTERNET_6].map(|family| Transport {
        version: VERSION,
        kind: STREAM,
        protocol: TCP,
        family,
        provider: MODULE.id,
    });
    let len = size_of_val(&transports) as u64;
    if to == 0 || room < len {
        return Err(BUFFER_TOO_SMALL);
    }
    unsafe { (to as *mut [Transport; 2]).write(transports) };
    Ok(len)
}

unsafe extern "win64" fn control(
    client: *mut Client,
    code: u32,
    input_len: u64,
    input: u64,
    room: u64,
    output: u64,
    output_len: *mut u64,
    irp: *mut Irp,
) -> u32 {
    let (input, output) = ([input, input_len], [output, room]);
    unsafe {
        if code == question::TRANSPORTS_CHANGE {
            return order(irp, &raw mut (*client).changes, Ok(Wish::AwaitTransports));
        }
        if !irp.is_null() {
            io::enter(irp);
        }
        let result = match code {
            question::TRANSPORTS => tell_transports(output),
            question::KEEP_DESCRIPTOR => keep_descriptor(input, output),
            question::RELEASE_DESCRIPTOR if input[0] != 0 => {
                let kept = (input[0] as *const *mut u8).read();
                if let Some(kept) = NonNull::new(kept) {
                    memory::give_back(kept);
                }
                Ok(0)
            }
            question::EVENTS_OF_ALL => event::mask_of(input).map(|mask| {
                (*client).mask.store(mask, Ordering::Release);
                0
            }),
            _ => Err(INVALID_DEVICE_REQUEST),
        };
        if let (Ok(len), Some(to)) = (result, output_len.as_mut()) {
            *to = len;
        }
        finish(irp, result);
        result.map_or_else(|status| status, |_| SUCCESS)
    }
}

unsafe fn refuse(irp: *mut Irp) -> u32 {
    unsafe {
        io::enter(irp);
        finish(irp, Err(NOT_SUPPORTED));
    }
    NOT_SUPPORTED
}

unsafe extern "win64" fn find_addresses(
    _client: *const Client,
    _node: *const u8,
    _service: *const u8,
    _space: u32,
    _provider: *const Guid,
    _hints: *const u8,
    _to: *mut *mut u8,
    _process: *mut u8,
    _thread: *mut u8,
    irp: *mut Irp,
) -> u32 {
    unsafe { refuse(irp) }
}

unsafe extern "win64" fn free_addresses(_client: *const Client, _addresses: *mut u8) {}

unsafe extern "win64" fn find_name(
    _client: *const Client,
    _address: *const u8,
    _len: u32,
    _node: *mut u8,
    _service: *mut u8,
    _flags: u32,
    _process: *mut u8,
    _thread: *mut u8,
    irp: *mut Irp,
) -> u32 {
    unsafe { refuse(irp) }
}
