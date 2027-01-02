use core::ptr;

use crate::mdl::Mdl;

#[derive(Clone, Copy)]
#[repr(C)]
pub(super) struct Buffer {
    pub(super) mdl: *mut Mdl,
    pub(super) offset: u32,
    pub(super) len: u64,
}

impl Buffer {
    unsafe fn visit(self, start: u64, len: u64, mut visit: impl FnMut(*mut u8, u64, usize)) {
        let mut skipped = u64::from(self.offset) + start;
        let mut rest = len.min(self.len.saturating_sub(start));
        let mut done = 0;
        let mut mdl = self.mdl;
        unsafe {
            while rest != 0 && !mdl.is_null() {
                let count = u64::from((*mdl).count);
                let here = count.saturating_sub(skipped).min(rest);
                if here != 0 {
                    let place = (Mdl::mapped(mdl) + skipped) as *mut u8;
                    visit(place, done, here as usize);
                    done += here;
                    rest -= here;
                }
                skipped = skipped.saturating_sub(count);
                mdl = (*mdl).next;
            }
        }
    }

    pub(super) unsafe fn read(self, start: u64, to: *mut u8, len: u64) -> u64 {
        let mut read = 0;
        unsafe {
            self.visit(start, len, |place, at, len| {
                ptr::copy_nonoverlapping(place, to.add(at as usize), len);
                read += len as u64;
            });
        }
        read
    }

    pub(super) unsafe fn write(self, start: u64, from: *const u8, len: u64) -> u64 {
        let mut written = 0;
        unsafe {
            self.visit(start, len, |place, at, len| {
                ptr::copy_nonoverlapping(from.add(at as usize), place, len);
                written += len as u64;
            });
        }
        written
    }
}
