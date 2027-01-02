use core::mem::transmute;
use core::ptr::{self, NonNull};
use core::sync::atomic::{AtomicBool, AtomicPtr, AtomicU32, AtomicU64, Ordering};

use rikka_nt_executive::Tag;

use super::buffer::Buffer;
use super::endpoint::{ADDRESS_CHANGE, Arrived, Endpoint, ROUTE_CHANGE};
use super::line::{Control, Job, Line, Opening, Wish, finish};
use super::{AddressOf, Events, Role, event, tables};
use crate::io::Irp;
use crate::mdl::{self, Mdl};
use crate::status::{INSUFFICIENT_RESOURCES, INVALID_DEVICE_REQUEST, PENDING, SUCCESS};
use crate::{memory, object, thread};

const TAG: Tag = Tag(u32::from_le_bytes(*b"Sock"));
const PRIORITY: i8 = 10;
const CHUNK: usize = 0x4000;
const IS_ABORTIVE: u32 = 1;

mod option {
    pub(super) const SETS: u32 = 0;
    pub(super) const CONTROLS: u32 = 2;
    pub(super) const OF_SOCKET: u32 = 0xffff;
    pub(super) const SECURITY: u32 = 0x4001;
    pub(super) const EVENTS: u32 = 0x4002;
}

#[repr(C)]
struct Indication {
    next: *mut Indication,
    buffer: Buffer,
}

#[repr(C)]
struct Arrival {
    indication: Indication,
    data: [u8; CHUNK],
}

impl Arrival {
    unsafe fn read(from: Endpoint) -> Result<(NonNull<Self>, u64), u32> {
        let made = memory::take(size_of::<Self>(), TAG).ok_or(INSUFFICIENT_RESOURCES)?;
        let arrival = made.cast::<Self>();
        unsafe {
            let data = (&raw mut (*arrival.as_ptr()).data).cast::<u8>();
            match from.receive(data, CHUNK as u64) {
                Ok(len) => Ok((arrival, len)),
                Err(status) => {
                    memory::give_back(made);
                    Err(status)
                }
            }
        }
    }

    unsafe fn describe(this: NonNull<Self>, start: u64, len: u64) -> Option<*mut Indication> {
        unsafe {
            let this = this.as_ptr();
            let data = (&raw const (*this).data) as u64 + start;
            (*this).indication = Indication {
                next: ptr::null_mut(),
                buffer: Buffer {
                    mdl: mdl::describe(data, len as u32)?,
                    offset: 0,
                    len,
                },
            };
            Some(&raw mut (*this).indication)
        }
    }

    unsafe fn forget_description(this: NonNull<Self>) {
        unsafe {
            let mdl: *mut Mdl = (*this.as_ptr()).indication.buffer.mdl;
            mdl::free(mdl);
        }
    }
}

#[repr(C)]
pub(super) struct Socket {
    table: *const *const (),
    references: AtomicU32,
    role: Role,
    family: u16,
    kind: u16,
    protocol: u32,
    endpoint: Endpoint,
    context: AtomicU64,
    events: AtomicPtr<u64>,
    mask: AtomicU32,
    is_ready: AtomicBool,
    is_closing: AtomicBool,
    closer: AtomicPtr<Irp>,
    orders: Line,
    arrivals: Line,
}

type Accepted = unsafe extern "win64" fn(
    u64,
    u32,
    *const u8,
    *const u8,
    *mut Socket,
    *mut u64,
    *mut Events,
) -> u32;
type Received = unsafe extern "win64" fn(u64, u32, *mut Indication, u64, *mut u64) -> u32;
type Disconnected = unsafe extern "win64" fn(u64, u32) -> u32;

struct Left {
    arrival: NonNull<Arrival>,
    start: u64,
    len: u64,
}

impl Left {
    unsafe fn advance(mut self, by: u64) -> Option<Self> {
        self.start += by;
        self.len -= by;
        if self.len != 0 {
            return Some(self);
        }
        unsafe { memory::give_back(self.arrival.cast()) };
        None
    }
}

impl Socket {
    fn make(endpoint: Endpoint, opening: &Opening) -> Result<NonNull<Self>, u32> {
        const OPENER_AND_THREADS: u32 = 3;
        let made = memory::take(size_of::<Self>(), TAG).ok_or(INSUFFICIENT_RESOURCES)?;
        let socket = made.cast::<Self>();
        unsafe {
            let place = socket.as_ptr();
            place.cast::<u8>().write_bytes(0, size_of::<Self>());
            (*place).table = tables::of(opening.role);
            (*place).references = AtomicU32::new(OPENER_AND_THREADS);
            (*place).role = opening.role;
            (*place).family = opening.family;
            (*place).kind = opening.kind;
            (*place).protocol = opening.protocol;
            (*place).endpoint = endpoint;
            (*place).context = AtomicU64::new(opening.context);
            (*place).events = AtomicPtr::new(opening.events.cast_mut());
            (*place).mask = AtomicU32::new(opening.mask);
            Line::begin(&raw mut (*place).orders);
            Line::begin(&raw mut (*place).arrivals);
        }
        Ok(socket)
    }

    unsafe fn begin(this: NonNull<Self>) -> Result<(), u32> {
        unsafe {
            for (index, routine) in [follow_orders as thread::Routine, follow_arrivals]
                .into_iter()
                .enumerate()
            {
                let Some(made) = thread::create(routine, this.as_ptr().cast(), PRIORITY) else {
                    this.as_ref().is_closing.store(true, Ordering::Release);
                    Line::signal(&raw mut (*this.as_ptr()).orders);
                    for _ in index..2 {
                        Self::release(this);
                    }
                    return Err(INSUFFICIENT_RESOURCES);
                };
                object::dereference(made.cast());
            }
        }
        Ok(())
    }

    pub(super) unsafe fn open(opening: &Opening) -> Result<u64, u32> {
        let endpoint = Endpoint::open(opening.family, opening.kind, opening.protocol)?;
        unsafe {
            let socket = Self::make(endpoint, opening).inspect_err(|_| endpoint.close())?;
            let begun = Self::begin(socket).and_then(|()| {
                if let Some(local) = &opening.local {
                    Self::bind(socket, local)?;
                }
                let remote = opening.remote.as_ref();
                remote.map_or(Ok(()), |remote| Self::connect(socket, remote))
            });
            if let Err(status) = begun {
                Self::close(socket, ptr::null_mut());
                return Err(status);
            }
            Ok(socket.as_ptr() as u64)
        }
    }

    unsafe fn release(this: NonNull<Self>) {
        unsafe {
            let socket = this.as_ptr();
            if (*socket).references.fetch_sub(1, Ordering::AcqRel) != 1 {
                return;
            }
            (*socket).endpoint.close();
            let closer = (*socket).closer.load(Ordering::Acquire);
            memory::give_back(this.cast());
            finish(closer, Ok(0));
        }
    }

    pub(super) unsafe fn close(this: NonNull<Self>, irp: *mut Irp) {
        unsafe {
            let socket = this.as_ptr();
            (*socket).closer.store(irp, Ordering::Release);
            (*socket).is_closing.store(true, Ordering::Release);
            let _ = (*socket).endpoint.stop();
            (*socket).endpoint.cancel();
            Line::signal(&raw mut (*socket).orders);
            Line::signal(&raw mut (*socket).arrivals);
            Self::release(this);
        }
    }

    pub(super) unsafe fn order(this: NonNull<Self>, job: NonNull<Job>) {
        unsafe {
            let socket = this.as_ptr();
            let line = match job.as_ref().wish {
                Wish::Receive { .. } | Wish::Accept { .. } | Wish::AwaitChange(_) => {
                    &raw mut (*socket).arrivals
                }
                _ => &raw mut (*socket).orders,
            };
            Line::add(line, job);
        }
    }

    fn is_closing(&self) -> bool {
        self.is_closing.load(Ordering::Acquire)
    }

    fn wants(&self, event: u32) -> bool {
        self.mask.load(Ordering::Acquire) & event != 0
    }

    fn event(&self, index: usize) -> Option<u64> {
        let events = self.events.load(Ordering::Acquire);
        let routine = (!events.is_null()).then(|| unsafe { events.add(index).read() });
        routine.filter(|&routine| routine != 0)
    }

    unsafe fn become_ready(this: NonNull<Self>) {
        unsafe {
            this.as_ref().is_ready.store(true, Ordering::Release);
            Line::signal(&raw mut (*this.as_ptr()).arrivals);
        }
    }

    unsafe fn bind(this: NonNull<Self>, address: &AddressOf) -> Result<(), u32> {
        unsafe {
            let socket = this.as_ref();
            socket.endpoint.bind(address)?;
            if socket.role == Role::Listener {
                socket.endpoint.listen()?;
                Self::become_ready(this);
            }
        }
        Ok(())
    }

    unsafe fn connect(this: NonNull<Self>, address: &AddressOf) -> Result<(), u32> {
        unsafe {
            this.as_ref().endpoint.connect(address)?;
            Self::become_ready(this);
        }
        Ok(())
    }

    unsafe fn send(&self, buffer: Buffer) -> Result<u64, u32> {
        let block = memory::take(CHUNK, TAG).ok_or(INSUFFICIENT_RESOURCES)?;
        let mut sent = 0;
        let mut result = Ok(());
        unsafe {
            while sent < buffer.len && result.is_ok() {
                let len = buffer.read(sent, block.as_ptr(), CHUNK as u64);
                if len == 0 {
                    break;
                }
                let mut gone = 0;
                while gone < len {
                    let rest = block.add(gone as usize).as_ptr();
                    match self.endpoint.send(rest, len - gone) {
                        Ok(0) => {
                            result = Err(INVALID_DEVICE_REQUEST);
                            break;
                        }
                        Ok(count) => gone += count,
                        Err(status) => {
                            result = Err(status);
                            break;
                        }
                    }
                }
                sent += gone;
            }
            memory::give_back(block);
        }
        result.map(|()| sent)
    }

    unsafe fn disconnect(&self, last: Option<Buffer>, is_abortive: bool) -> Result<u64, u32> {
        if is_abortive {
            return self.endpoint.stop().map(|()| 0);
        }
        if let Some(last) = last {
            unsafe { self.send(last)? };
        }
        self.endpoint.stop_sending().map(|()| 0)
    }

    pub(super) unsafe fn choose_events(this: NonNull<Self>, input: [u64; 2]) -> Result<u64, u32> {
        unsafe {
            let socket = this.as_ref();
            let mask = event::mask_of(input)?;
            if mask & event::IS_OFF == 0 {
                socket.mask.fetch_or(mask, Ordering::AcqRel);
            } else {
                socket.mask.fetch_and(!mask, Ordering::AcqRel);
            }
            Line::signal(&raw mut (*this.as_ptr()).arrivals);
        }
        Ok(0)
    }

    unsafe fn control(&self, control: &Control) -> Result<u64, u32> {
        if control.is_of_socket(option::SECURITY) {
            return Ok(0);
        }
        let len = self.endpoint.change_option(control)?;
        if let Some(to) = unsafe { control.output_len.as_mut() } {
            *to = len;
        }
        Ok(len)
    }

    unsafe fn obey(this: NonNull<Self>, job: NonNull<Job>) {
        unsafe {
            let socket = this.as_ref();
            let result = match &job.as_ref().wish {
                Wish::Bind(address) => Self::bind(this, address).map(|()| 0),
                Wish::Connect(address, first) => Self::connect(this, address)
                    .and_then(|()| first.map_or(Ok(0), |first| socket.send(first))),
                Wish::TellLocalAddress(to) => {
                    let address = socket.endpoint.local_address();
                    address.map(|address| address.write(*to))
                }
                Wish::TellRemoteAddress(to) => {
                    let address = socket.endpoint.remote_address();
                    address.map(|address| address.write(*to))
                }
                Wish::Send(buffer) => socket.send(*buffer),
                Wish::Disconnect { last, is_abortive } => socket.disconnect(*last, *is_abortive),
                Wish::Control(control) => socket.control(control),
                _ => Err(INVALID_DEVICE_REQUEST),
            };
            Job::finish(job, result);
        }
    }

    unsafe fn fill(job: &mut Job, left: Left) -> (Option<Left>, bool) {
        let Wish::Receive { to, fills } = job.wish else {
            return (Some(left), true);
        };
        unsafe {
            let data = (&raw const (*left.arrival.as_ptr()).data).cast::<u8>();
            let data = data.add(left.start as usize);
            let written = to.write(job.done, data, left.len);
            job.done += written;
            let is_done = !fills || job.done >= to.len;
            (left.advance(written), is_done)
        }
    }

    unsafe fn indicate(&self, left: Left) -> Result<Option<Left>, Left> {
        const NOT_ACCEPTED: u32 = 0xc000_021b;
        let Some(receive) = self.event(event::RECEIVE_AT) else {
            return Err(left);
        };
        unsafe {
            let receive: Received = transmute::<u64, Received>(receive);
            let Some(indication) = Arrival::describe(left.arrival, left.start, left.len) else {
                return Err(left);
            };
            let context = self.context.load(Ordering::Acquire);
            let mut accepted = left.len;
            match receive(context, 0, indication, left.len, &raw mut accepted) {
                PENDING => Ok(None),
                NOT_ACCEPTED => {
                    Arrival::forget_description(left.arrival);
                    Err(left)
                }
                _ => {
                    Arrival::forget_description(left.arrival);
                    let len = left.len;
                    match left.advance(accepted.min(len)) {
                        Some(left) => Err(left),
                        None => Ok(None),
                    }
                }
            }
        }
    }

    unsafe fn tell_ended(&self, flags: u32) {
        if !self.wants(event::DISCONNECT) || self.is_closing() {
            return;
        }
        if let Some(disconnected) = self.event(event::DISCONNECT_AT) {
            unsafe {
                let disconnected = transmute::<u64, Disconnected>(disconnected);
                disconnected(self.context.load(Ordering::Acquire), flags);
            }
        }
    }

    unsafe fn follow_connection(this: NonNull<Self>) {
        let line = unsafe { &raw mut (*this.as_ptr()).arrivals };
        let socket = unsafe { this.as_ref() };
        let mut left: Option<Left> = None;
        let mut waits_for_receive = false;
        let mut ended: Option<Result<u64, u32>> = None;
        unsafe {
            while !socket.is_closing() {
                let may_indicate = socket.wants(event::RECEIVE) && !waits_for_receive;
                if left.is_some() || ended.is_some() {
                    if let Some(mut job) = Line::take(line) {
                        if let (Some(ended), None) = (ended, &left) {
                            let done = job.as_ref().done;
                            let result = if done == 0 { ended } else { Ok(done) };
                            Job::finish(job, result);
                            continue;
                        }
                        let Some(given) = left.take() else {
                            continue;
                        };
                        let (rest, is_done) = Self::fill(job.as_mut(), given);
                        left = rest;
                        waits_for_receive &= left.is_some();
                        if is_done {
                            let done = job.as_ref().done;
                            Job::finish(job, Ok(done));
                        } else {
                            Line::put_back(line, job);
                        }
                        continue;
                    }
                    if may_indicate && let Some(given) = left.take() {
                        match socket.indicate(given) {
                            Ok(rest) => left = rest,
                            Err(rest) => {
                                left = Some(rest);
                                waits_for_receive = true;
                            }
                        }
                        continue;
                    }
                    Line::wait(line);
                    continue;
                }
                let is_ready = socket.is_ready.load(Ordering::Acquire);
                if !is_ready || !may_indicate && !Line::has_jobs(line) {
                    Line::wait(line);
                    continue;
                }
                match Arrival::read(socket.endpoint) {
                    Ok((arrival, 0)) => {
                        memory::give_back(arrival.cast());
                        ended = Some(Ok(0));
                        socket.tell_ended(0);
                    }
                    Ok((arrival, len)) => {
                        left = Some(Left {
                            arrival,
                            start: 0,
                            len,
                        });
                    }
                    Err(status) => {
                        ended = Some(Err(status));
                        socket.tell_ended(IS_ABORTIVE);
                    }
                }
            }
            if let Some(left) = left {
                memory::give_back(left.arrival.cast());
            }
        }
    }

    unsafe fn take_connection(
        &self,
        arrived: &Arrived,
    ) -> Result<(NonNull<Self>, [AddressOf; 2]), u32> {
        let endpoint = Endpoint::open(self.family, self.kind, self.protocol)?;
        let opening = Opening {
            role: Role::Connection,
            family: self.family,
            kind: self.kind,
            protocol: self.protocol,
            context: 0,
            events: ptr::null(),
            mask: 0,
            local: None,
            remote: None,
        };
        let made = self
            .endpoint
            .accept(arrived, endpoint)
            .and_then(|()| endpoint.local_address())
            .and_then(|local| Ok((Self::make(endpoint, &opening)?, local)));
        let (socket, local) = made.inspect_err(|_| endpoint.close())?;
        unsafe {
            let begun = Self::begin(socket);
            begun.inspect_err(|_| Self::close(socket, ptr::null_mut()))?;
        }
        Ok((socket, [local, arrived.address]))
    }

    unsafe fn offer(&self, made: NonNull<Self>, addresses: &[AddressOf; 2]) -> bool {
        let Some(accept) = self.event(event::ACCEPT_AT) else {
            return false;
        };
        unsafe {
            let accept = transmute::<u64, Accepted>(accept);
            let [local, remote] = addresses;
            let (mut context, mut events) = (0, ptr::null());
            let status = accept(
                self.context.load(Ordering::Acquire),
                0,
                local.bytes.as_ptr(),
                remote.bytes.as_ptr(),
                made.as_ptr(),
                &raw mut context,
                &raw mut events,
            );
            if status == SUCCESS {
                Self::belong(made, context, events, self.mask.load(Ordering::Acquire));
            }
            status == SUCCESS
        }
    }

    unsafe fn belong(made: NonNull<Self>, context: u64, events: Events, mask: u32) {
        unsafe {
            let socket = made.as_ref();
            socket.context.store(context, Ordering::Release);
            socket.events.store(events.cast_mut(), Ordering::Release);
            socket.mask.store(mask, Ordering::Release);
            Self::become_ready(made);
        }
    }

    unsafe fn follow_arrivals_of_listener(this: NonNull<Self>) {
        let line = unsafe { &raw mut (*this.as_ptr()).arrivals };
        let socket = unsafe { this.as_ref() };
        unsafe {
            while !socket.is_closing() {
                let is_ready = socket.is_ready.load(Ordering::Acquire);
                if !is_ready || !socket.wants(event::ACCEPT) && !Line::has_jobs(line) {
                    Line::wait(line);
                    continue;
                }
                let Ok(arrived) = socket.endpoint.wait_for_arrival() else {
                    if !socket.is_closing() {
                        Line::wait(line);
                    }
                    continue;
                };
                let Ok((made, addresses)) = socket.take_connection(&arrived) else {
                    continue;
                };
                let Some(job) = Line::take(line) else {
                    if !socket.offer(made, &addresses) {
                        Self::close(made, ptr::null_mut());
                    }
                    continue;
                };
                if let Wish::Accept {
                    context,
                    events,
                    addresses: to,
                } = job.as_ref().wish
                {
                    for (address, to) in addresses.iter().zip(to) {
                        address.write(to);
                    }
                    Self::belong(made, context, events, 0);
                }
                Job::finish(job, Ok(made.as_ptr() as u64));
            }
        }
    }

    unsafe fn follow_changes(this: NonNull<Self>) {
        let line = unsafe { &raw mut (*this.as_ptr()).arrivals };
        let socket = unsafe { this.as_ref() };
        unsafe {
            while !socket.is_closing() {
                let Some(job) = Line::take(line) else {
                    Line::wait(line);
                    continue;
                };
                let result = match job.as_ref().wish {
                    Wish::AwaitChange(wanted) => socket.endpoint.await_change(wanted),
                    _ => Err(INVALID_DEVICE_REQUEST),
                };
                Job::finish(job, result);
            }
        }
    }

    pub(super) unsafe fn give_back(indication: *mut u8) {
        let mut indication = indication.cast::<Indication>();
        while let Some(arrival) = NonNull::new(indication.cast::<Arrival>()) {
            unsafe {
                indication = (*indication).next;
                Arrival::forget_description(arrival);
                memory::give_back(arrival.cast());
            }
        }
    }
}

impl Control {
    fn is_of_socket(&self, code: u32) -> bool {
        self.request != option::CONTROLS && self.level == option::OF_SOCKET && self.code == code
    }

    pub(super) fn chooses_events(&self) -> bool {
        self.request == option::SETS && self.is_of_socket(option::EVENTS)
    }
}

pub(super) fn wish_of(control: Control) -> Wish {
    match control.code {
        code @ (ROUTE_CHANGE | ADDRESS_CHANGE) if control.request == option::CONTROLS => {
            Wish::AwaitChange(code)
        }
        _ => Wish::Control(control),
    }
}

unsafe extern "win64" fn follow_orders(socket: *mut u8) {
    unsafe {
        let socket = NonNull::new_unchecked(socket.cast::<Socket>());
        let line = &raw mut (*socket.as_ptr()).orders;
        while !socket.as_ref().is_closing() {
            match Line::take(line) {
                Some(job) => Socket::obey(socket, job),
                None => Line::wait(line),
            }
        }
        Line::refuse_all(line);
        Socket::release(socket);
    }
}

unsafe extern "win64" fn follow_arrivals(socket: *mut u8) {
    unsafe {
        let socket = NonNull::new_unchecked(socket.cast::<Socket>());
        match socket.as_ref().role {
            Role::Basic => Socket::follow_changes(socket),
            Role::Listener => Socket::follow_arrivals_of_listener(socket),
            Role::Connection => Socket::follow_connection(socket),
        }
        Line::refuse_all(&raw mut (*socket.as_ptr()).arrivals);
        Socket::release(socket);
    }
}
