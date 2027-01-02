mod block;
mod completions;
pub(crate) mod kinds;
mod offer;
mod parcel;
mod queue;
mod send;
mod shape;

use rikka_nt_abi::Plain;

use crate::geometry::Point;
use crate::session::Session;

pub(crate) use block::Block;
pub(crate) use completions::Refusal;
pub(crate) use offer::{Offer, Verdict};
pub(crate) use parcel::Parcel;
pub(crate) use queue::{Input, Queue, Tracked};
pub(crate) use send::{
    Incoming, Manner, Routine, call_procedure, call_through, call_window, incoming, notify, post,
    reply_early, send, send_from_program, send_parcel, send_structure,
};

pub(crate) const WM_DISPATCH_NOTIFY: u32 = 0x0060;
pub(crate) const WM_CREATE: u32 = 0x0001;
pub(crate) const WM_DESTROY: u32 = 0x0002;
pub(crate) const WM_MOVE: u32 = 0x0003;
pub(crate) const WM_SIZE: u32 = 0x0005;
pub(crate) const WM_ACTIVATE: u32 = 0x0006;
pub(crate) const WM_SETFOCUS: u32 = 0x0007;
pub(crate) const WM_KILLFOCUS: u32 = 0x0008;
pub(crate) const WM_CANCELMODE: u32 = 0x001f;
pub(crate) const WM_ENABLE: u32 = 0x000a;
pub(crate) const WM_SETREDRAW: u32 = 0x000b;
pub(crate) const WM_SETTEXT: u32 = 0x000c;
pub(crate) const WM_GETTEXT: u32 = 0x000d;
pub(crate) const WM_GETTEXTLENGTH: u32 = 0x000e;
pub(crate) const WM_PAINT: u32 = 0x000f;
pub(crate) const WM_CLOSE: u32 = 0x0010;
pub(crate) const WM_CHILDACTIVATE: u32 = 0x0022;
pub(crate) const WM_QUIT: u32 = 0x0012;
pub(crate) const WM_ERASEBKGND: u32 = 0x0014;
pub(crate) const WM_SHOWWINDOW: u32 = 0x0018;
pub(crate) const WM_ACTIVATEAPP: u32 = 0x001c;
pub(crate) const WM_SETCURSOR: u32 = 0x0020;
pub(crate) const WM_MOUSEACTIVATE: u32 = 0x0021;
pub(crate) const WM_GETMINMAXINFO: u32 = 0x0024;
pub(crate) const WM_WINDOWPOSCHANGING: u32 = 0x0046;
pub(crate) const WM_WINDOWPOSCHANGED: u32 = 0x0047;
pub(crate) const WM_GETICON: u32 = 0x007f;
pub(crate) const WM_SETICON: u32 = 0x0080;
pub(crate) const WM_NCCREATE: u32 = 0x0081;
pub(crate) const WM_NCDESTROY: u32 = 0x0082;
pub(crate) const WM_NCCALCSIZE: u32 = 0x0083;
pub(crate) const WM_NCHITTEST: u32 = 0x0084;
pub(crate) const WM_NCPAINT: u32 = 0x0085;
pub(crate) const WM_NCACTIVATE: u32 = 0x0086;
pub(crate) const WM_KEYDOWN: u32 = 0x0100;
pub(crate) const WM_KEYUP: u32 = 0x0101;
pub(crate) const WM_CHAR: u32 = 0x0102;
pub(crate) const WM_SYSKEYDOWN: u32 = 0x0104;
pub(crate) const WM_SYSKEYUP: u32 = 0x0105;
pub(crate) const WM_SYSCHAR: u32 = 0x0106;
pub(crate) const WM_SYSCOMMAND: u32 = 0x0112;
pub(crate) const WM_TIMER: u32 = 0x0113;
pub(crate) const WM_MOUSEMOVE: u32 = 0x0200;
pub(crate) const WM_PARENTNOTIFY: u32 = 0x0210;

#[derive(Clone, Copy, Debug, Default)]
#[repr(C)]
pub(crate) struct Message {
    pub(crate) window: u64,
    pub(crate) number: u32,
    pub(crate) padding: u32,
    pub(crate) wide: u64,
    pub(crate) long: u64,
    pub(crate) time: u32,
    pub(crate) point: Point,
    pub(crate) private: u32,
}

unsafe impl Plain for Message {}

impl Message {
    pub(crate) fn new(window: u32, number: u32, wide: u64, long: u64) -> Self {
        Self {
            window: window.into(),
            number,
            wide,
            long,
            time: milliseconds(),
            ..Self::default()
        }
    }
}

pub(crate) fn milliseconds() -> u32 {
    rikka_nt_kernel::subsystem::tick_milliseconds() as u32
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Filter {
    pub(crate) window: u32,
    pub(crate) first: u32,
    pub(crate) last: u32,
    pub(crate) kinds: u32,
}

impl Filter {
    pub(crate) const EVERYTHING: Self = Self {
        window: 0,
        first: 0,
        last: 0,
        kinds: kinds::ALL,
    };

    fn accepts_number(&self, number: u32) -> bool {
        self.first == 0 && self.last == 0 || (self.first..=self.last).contains(&number)
    }

    fn accepts_window(&self, window: u32) -> bool {
        match self.window {
            0 => true,
            u32::MAX => window == 0,
            wanted => {
                window == wanted
                    || Session::current()
                        .is_ok_and(|session| session.windows.lock().is_within(window, wanted))
            }
        }
    }

    fn accepts(&self, message: &Message) -> bool {
        self.accepts_number(message.number) && self.accepts_window(message.window as u32)
    }
}

pub(crate) fn bytes_of<T: Plain>(value: &T) -> Vec<u8> {
    unsafe { std::slice::from_raw_parts(std::ptr::from_ref(value).cast::<u8>(), size_of::<T>()) }
        .to_vec()
}
