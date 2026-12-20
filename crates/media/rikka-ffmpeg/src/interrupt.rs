use core::ffi::{c_int, c_void};
use std::sync::Arc;
use std::sync::atomic::{AtomicU8, Ordering};

use crate::avformat::AVIOInterruptCB;

const CLOSED: u8 = 1;
const ABORTED: u8 = 2;

#[derive(Clone, Debug, Default)]
pub struct Interrupt(Arc<AtomicU8>);

impl Interrupt {
    #[must_use]
    pub fn new() -> Interrupt {
        Interrupt::default()
    }

    pub fn interrupt(&self) {
        self.0.fetch_or(CLOSED, Ordering::AcqRel);
    }

    pub fn abort(&self) {
        self.0.fetch_or(ABORTED, Ordering::AcqRel);
    }

    pub fn resume(&self) {
        self.0.fetch_and(!ABORTED, Ordering::AcqRel);
    }

    pub(crate) fn callback(&self) -> AVIOInterruptCB {
        AVIOInterruptCB {
            callback: Some(interrupted),
            opaque: Arc::as_ptr(&self.0).cast_mut().cast(),
        }
    }
}

unsafe extern "C" fn interrupted(opaque: *mut c_void) -> c_int {
    let flag = unsafe { &*opaque.cast::<AtomicU8>() };
    c_int::from(flag.load(Ordering::Acquire) != 0)
}
