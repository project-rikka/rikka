use core::ptr::NonNull;

use super::buffer::Buffer;
use super::line::{Control, Job, Wish, finish};
use super::socket::{Socket, wish_of};
use super::{AddressOf, Events, Role};
use crate::io::{self, Irp};
use crate::status::{INSUFFICIENT_RESOURCES, INVALID_PARAMETER, PENDING, SUCCESS};

const IS_ABORTIVE: u32 = 1;
const FILLS: u32 = 2;

#[repr(transparent)]
pub(super) struct Table<const COUNT: usize>(pub(super) [*const (); COUNT]);

unsafe impl<const COUNT: usize> Sync for Table<COUNT> {}

static BASIC: Table<2> = Table([control as *const (), close as *const ()]);

static LISTENER: Table<6> = Table([
    control as *const (),
    close as *const (),
    bind as *const (),
    accept as *const (),
    finish_inspection as *const (),
    tell_local_address as *const (),
]);

static CONNECTION: Table<13> = Table([
    control as *const (),
    close as *const (),
    bind as *const (),
    connect as *const (),
    tell_local_address as *const (),
    tell_remote_address as *const (),
    send as *const (),
    receive as *const (),
    disconnect as *const (),
    release as *const (),
    connect_with as *const (),
    send_with as *const (),
    receive_with as *const (),
]);

pub(super) fn of(role: Role) -> *const *const () {
    match role {
        Role::Basic => BASIC.0.as_ptr(),
        Role::Listener => LISTENER.0.as_ptr(),
        Role::Connection => CONNECTION.0.as_ptr(),
    }
}

unsafe fn order(socket: NonNull<Socket>, irp: *mut Irp, wish: Option<Wish>) -> u32 {
    if irp.is_null() {
        return INVALID_PARAMETER;
    }
    unsafe {
        io::enter(irp);
        let Some(wish) = wish else {
            finish(irp, Err(INVALID_PARAMETER));
            return INVALID_PARAMETER;
        };
        let Some(job) = Job::new(irp, wish) else {
            finish(irp, Err(INSUFFICIENT_RESOURCES));
            return INSUFFICIENT_RESOURCES;
        };
        Socket::order(socket, job);
    }
    PENDING
}

unsafe extern "win64" fn control(
    socket: NonNull<Socket>,
    request: u32,
    code: u32,
    level: u32,
    input_len: u64,
    input: u64,
    room: u64,
    output: u64,
    output_len: *mut u64,
    irp: *mut Irp,
) -> u32 {
    let control = Control {
        request,
        code,
        level,
        input: [input, input_len],
        output: [output, room],
        output_len,
    };
    unsafe {
        if !control.chooses_events() {
            return order(socket, irp, Some(wish_of(control)));
        }
        let result = Socket::choose_events(socket, control.input);
        if !irp.is_null() {
            io::enter(irp);
            finish(irp, result);
        }
        result.err().unwrap_or(SUCCESS)
    }
}

unsafe extern "win64" fn close(socket: NonNull<Socket>, irp: *mut Irp) -> u32 {
    unsafe {
        io::enter(irp);
        Socket::close(socket, irp);
    }
    PENDING
}

unsafe extern "win64" fn bind(
    socket: NonNull<Socket>,
    address: *const u8,
    _flags: u32,
    irp: *mut Irp,
) -> u32 {
    unsafe { order(socket, irp, AddressOf::read(address).map(Wish::Bind)) }
}

unsafe extern "win64" fn accept(
    socket: NonNull<Socket>,
    _flags: u32,
    context: u64,
    events: Events,
    local: *mut u8,
    remote: *mut u8,
    irp: *mut Irp,
) -> u32 {
    let wish = Wish::Accept {
        context,
        events,
        addresses: [local, remote],
    };
    unsafe { order(socket, irp, Some(wish)) }
}

unsafe extern "win64" fn finish_inspection(
    _socket: NonNull<Socket>,
    _inspection: *const u8,
    _action: u32,
    irp: *mut Irp,
) -> u32 {
    unsafe {
        io::enter(irp);
        finish(irp, Ok(0));
    }
    SUCCESS
}

unsafe extern "win64" fn tell_local_address(
    socket: NonNull<Socket>,
    to: *mut u8,
    irp: *mut Irp,
) -> u32 {
    unsafe { order(socket, irp, Some(Wish::TellLocalAddress(to))) }
}

unsafe extern "win64" fn tell_remote_address(
    socket: NonNull<Socket>,
    to: *mut u8,
    irp: *mut Irp,
) -> u32 {
    unsafe { order(socket, irp, Some(Wish::TellRemoteAddress(to))) }
}

unsafe extern "win64" fn connect(
    socket: NonNull<Socket>,
    address: *const u8,
    _flags: u32,
    irp: *mut Irp,
) -> u32 {
    unsafe {
        let wish = AddressOf::read(address).map(|address| Wish::Connect(address, None));
        order(socket, irp, wish)
    }
}

unsafe extern "win64" fn connect_with(
    socket: NonNull<Socket>,
    address: *const u8,
    first: *const Buffer,
    _flags: u32,
    irp: *mut Irp,
) -> u32 {
    unsafe {
        let first = first.as_ref().copied();
        let wish = AddressOf::read(address).map(|address| Wish::Connect(address, first));
        order(socket, irp, wish)
    }
}

unsafe extern "win64" fn send(
    socket: NonNull<Socket>,
    buffer: *const Buffer,
    _flags: u32,
    irp: *mut Irp,
) -> u32 {
    unsafe { order(socket, irp, buffer.as_ref().copied().map(Wish::Send)) }
}

unsafe extern "win64" fn send_with(
    socket: NonNull<Socket>,
    buffer: *const Buffer,
    flags: u32,
    _control_len: u32,
    _control: *const u8,
    irp: *mut Irp,
) -> u32 {
    unsafe { send(socket, buffer, flags, irp) }
}

unsafe extern "win64" fn receive(
    socket: NonNull<Socket>,
    buffer: *const Buffer,
    flags: u32,
    irp: *mut Irp,
) -> u32 {
    let wish = unsafe { buffer.as_ref() }.map(|&to| Wish::Receive {
        to,
        fills: flags & FILLS != 0,
    });
    unsafe { order(socket, irp, wish) }
}

unsafe extern "win64" fn receive_with(
    socket: NonNull<Socket>,
    buffer: *const Buffer,
    flags: u32,
    control_len: *mut u32,
    _control: *mut u8,
    _control_flags: *mut u32,
    irp: *mut Irp,
) -> u32 {
    unsafe {
        if let Some(len) = control_len.as_mut() {
            *len = 0;
        }
        receive(socket, buffer, flags, irp)
    }
}

unsafe extern "win64" fn disconnect(
    socket: NonNull<Socket>,
    last: *const Buffer,
    flags: u32,
    irp: *mut Irp,
) -> u32 {
    let wish = Wish::Disconnect {
        last: unsafe { last.as_ref() }.copied(),
        is_abortive: flags & IS_ABORTIVE != 0,
    };
    unsafe { order(socket, irp, Some(wish)) }
}

unsafe extern "win64" fn release(_socket: NonNull<Socket>, indication: *mut u8) -> u32 {
    unsafe { Socket::give_back(indication) };
    SUCCESS
}
