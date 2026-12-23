use std::ffi::c_void;
use std::sync::OnceLock;

unsafe extern "C" {
    fn mi_collect(force: bool);
    fn mi_thread_done();
    fn mi_thread_init();
    fn mi_is_in_heap_region(block: *const c_void) -> bool;
}

fn is_global() -> bool {
    static GLOBAL: OnceLock<bool> = OnceLock::new();
    *GLOBAL.get_or_init(|| {
        let block = Box::new(0_u64);
        unsafe { mi_is_in_heap_region((&raw const *block).cast()) }
    })
}

pub(crate) fn collect(force: bool) {
    if is_global() {
        unsafe { mi_collect(force) };
    }
}

pub(crate) fn release_thread() {
    if is_global() {
        unsafe {
            mi_thread_done();
            mi_thread_init();
        }
    }
}
