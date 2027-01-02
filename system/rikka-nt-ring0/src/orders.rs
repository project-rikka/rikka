use core::cell::UnsafeCell;
use core::mem::MaybeUninit;
use core::ptr::{self, NonNull};
use core::slice;
use core::sync::atomic::{AtomicI32, AtomicPtr, Ordering};

use rikka_nt_ring0_abi::{
    Asking, Boot, Call, Loading, MEMORY_BASE, Notice, ORDER_COUNT, Opening, Order, OrderKind,
    PAGE_LEN, order_state,
};

use crate::dispatcher::{self, Semaphore};
use crate::io::{self, FileObject};
use crate::process::{self, Process};
use crate::space::{self, Rights};
use crate::status::{INVALID_PARAMETER, NO_MEMORY, NOT_IMPLEMENTED};
use crate::{
    client, deferred, driver, exports, machine, module, nls, object, plug, processor, sockets,
    thread,
};

const WORKER_PRIORITY: i8 = 13;
const INVALID_ADDRESS: u32 = 0xc000_0141;

struct Arrivals {
    count: UnsafeCell<MaybeUninit<Semaphore>>,
    call: UnsafeCell<deferred::Call>,
}

unsafe impl Sync for Arrivals {}

static ARRIVALS: Arrivals = Arrivals {
    count: UnsafeCell::new(MaybeUninit::uninit()),
    call: UnsafeCell::new(deferred::Call::new(None, ptr::null_mut())),
};
static ORDERS: AtomicPtr<Order> = AtomicPtr::new(ptr::null_mut());
static RESTING_WORKERS: AtomicI32 = AtomicI32::new(0);

fn count() -> *mut Semaphore {
    ARRIVALS.count.get().cast()
}

fn order(number: usize) -> *mut Order {
    unsafe { ORDERS.load(Ordering::Acquire).add(number) }
}

pub(crate) fn begin(boot: &Boot) {
    ORDERS.store((MEMORY_BASE + boot.orders) as *mut Order, Ordering::Release);
    unsafe {
        Semaphore::begin(count(), 0, i32::MAX);
        deferred::Call::begin(ARRIVALS.call.get(), note, ptr::null_mut());
    }
    add_worker();
}

pub(crate) fn on_arrival() {
    unsafe { deferred::queue(ARRIVALS.call.get(), 0, 0) };
}

fn advance(number: usize, from: u32, to: u32) -> bool {
    let state = unsafe { &(*order(number)).state };
    state
        .compare_exchange(from, to, Ordering::AcqRel, Ordering::Acquire)
        .is_ok()
}

fn client_of(order: *mut Order) -> Option<u64> {
    unsafe {
        let address = (*order).arguments[0];
        let thread = match OrderKind::of((*order).kind)? {
            OrderKind::Ask => (*(address as *const Asking)).thread,
            OrderKind::Open => (*(address as *const Opening)).thread,
            OrderKind::Tell => (*(address as *const Notice)).thread,
            _ => 0,
        };
        (thread != 0).then_some(thread)
    }
}

fn is_handed_over(number: usize) -> bool {
    let Some(thread) = client_of(order(number)).and_then(process::known_client) else {
        return false;
    };
    unsafe {
        let is_settled = (*thread.as_ptr()).is_settled.load(Ordering::Acquire);
        let is_taken = is_settled && advance(number, order_state::ASKED, order_state::TAKEN);
        if is_taken {
            client::hand_over(thread.as_ptr(), number);
        }
        object::dereference(thread.cast());
        is_taken
    }
}

unsafe extern "win64" fn note(_: *mut deferred::Call, _: *mut u8, _: u64, _: u64) {
    let is_asked = |number: usize| {
        let state = unsafe { &(*order(number)).state };
        state.load(Ordering::Acquire) == order_state::ASKED
    };
    let arrived = (0..ORDER_COUNT)
        .filter(|&number| is_asked(number) && !is_handed_over(number))
        .filter(|&number| advance(number, order_state::ASKED, order_state::SEEN))
        .count();
    if arrived != 0 {
        let _ = unsafe { Semaphore::release(count(), arrived as i32) };
    }
}

fn add_worker() {
    RESTING_WORKERS.fetch_add(1, Ordering::AcqRel);
    match thread::create(work, ptr::null_mut(), WORKER_PRIORITY) {
        Some(made) => {
            unsafe { object::dereference(made.cast()) };
        }
        None => {
            RESTING_WORKERS.fetch_sub(1, Ordering::AcqRel);
        }
    }
}

unsafe extern "win64" fn work(_: *mut u8) {
    loop {
        unsafe { dispatcher::wait(&[count().cast()], false, ptr::null_mut(), None) };
        let taken =
            (0..ORDER_COUNT).find(|&number| advance(number, order_state::SEEN, order_state::TAKEN));
        let Some(number) = taken else {
            continue;
        };
        if RESTING_WORKERS.fetch_sub(1, Ordering::AcqRel) == 1 {
            add_worker();
        }
        if !unsafe { is_for_client(number) } {
            unsafe { perform(number) };
        }
        RESTING_WORKERS.fetch_add(1, Ordering::AcqRel);
    }
}

unsafe fn is_for_client(number: usize) -> bool {
    let Some(thread) = client_of(order(number)).and_then(|id| process::find_thread(id).ok()) else {
        return false;
    };
    unsafe {
        let is_settled = client::settle(thread.as_ptr());
        if is_settled {
            client::hand_over(thread.as_ptr(), number);
        }
        object::dereference(thread.cast());
        is_settled
    }
}

pub(crate) unsafe fn perform(number: usize) {
    let order = order(number);
    unsafe {
        let token = (*order).arguments[1];
        let done = carry_out((*order).kind, (*order).arguments);
        let (status, result) = done.map_or_else(|status| (status, 0), |result| (0, result));
        (*order).status = status;
        (*order).result = result;
        (*order).state.store(order_state::DONE, Ordering::Release);
        machine::ask(Call::Answered, [number as u64, token, 0, 0, 0, 0]);
    }
}

unsafe fn carry_out(kind: u32, [first, second, third]: [u64; 3]) -> Result<u64, u32> {
    match OrderKind::of(kind).ok_or(NOT_IMPLEMENTED)? {
        OrderKind::Reserve => {
            let pages = first.div_ceil(PAGE_LEN) as usize;
            let made = space::take(pages, Rights::DATA).ok_or(NO_MEMORY)?;
            Ok(made.as_ptr() as u64)
        }
        OrderKind::Release => {
            let place = NonNull::new(first as *mut u8).ok_or(INVALID_ADDRESS)?;
            module::forget(first);
            space::give_back(place).ok_or(INVALID_ADDRESS)?;
            Ok(0)
        }
        OrderKind::Load => unsafe { driver::load(&*(first as *const Loading)) },
        OrderKind::Open => unsafe { io::open(&*(first as *const Opening)) },
        OrderKind::Close => {
            unsafe { io::close(first as *mut FileObject) };
            Ok(0)
        }
        OrderKind::Ask => unsafe { io::ask(&*(first as *const Asking)) },
        OrderKind::Tell => Ok(unsafe { exports::tell(&*(first as *const Notice)) }),
        OrderKind::ForgetPages => {
            if let Some(process) = process::known(first) {
                let range = second..second + third;
                unsafe {
                    space::forget_of_program(Process::tables(process.as_ptr()), &range);
                    object::dereference(process.cast());
                }
            }
            Ok(0)
        }
        OrderKind::Cancel => {
            unsafe { io::cancel_asked(first as *mut FileObject, third) };
            Ok(0)
        }
        OrderKind::Finish => {
            unsafe { exports::finish_system_call(first, third) };
            Ok(0)
        }
        OrderKind::AddDevice => unsafe {
            let [name, len] = (third as *const [u64; 2]).read();
            let name = slice::from_raw_parts(name as *const u16, len as usize / 2);
            plug::add(
                first as *mut driver::Driver,
                second as *mut io::Device,
                name,
            )
        },
        OrderKind::PlaceLocks => {
            processor::place_locks(first);
            Ok(0)
        }
        OrderKind::PlaceLetters => {
            unsafe { nls::place(first as *const _) }.ok_or(INVALID_PARAMETER)?;
            Ok(0)
        }
        OrderKind::RemoveDevice => {
            let id = unsafe { slice::from_raw_parts(first as *const u16, second as usize / 2) };
            unsafe { plug::remove_named(id) }.map(|()| 0)
        }
        OrderKind::OfferSockets => unsafe { sockets::offer(first) }.map(|()| 0),
        OrderKind::Unload => unsafe { driver::unload(first as *mut driver::Driver) }.map(|()| 0),
    }
}
