#[cfg(not(feature = "system"))]
pub use mimalloc::MiMalloc as Heap;

#[cfg(feature = "system")]
pub use std::alloc::System as Heap;

#[cfg(target_os = "linux")]
const LARGEST_POOLED_BLOCK: libc::c_int = 128 * 1024;

#[macro_export]
macro_rules! global_allocator {
    () => {
        #[global_allocator]
        static RUST_HEAP: $crate::Heap = $crate::Heap;
    };
}

/// Hands the pages the Rust heap freed at least a second ago back to the operating system.
///
/// The heap otherwise does so only when a later allocation frees another page, which an idle
/// program never reaches, so call it once work settles.
pub fn return_free_rust_memory() {
    #[cfg(not(feature = "system"))]
    {
        unsafe extern "C" {
            fn mi_collect(force: bool);
        }
        unsafe { mi_collect(false) };
    }
}

#[cfg(target_os = "linux")]
pub fn return_large_glibc_blocks() {
    unsafe { libc::mallopt(libc::M_MMAP_THRESHOLD, LARGEST_POOLED_BLOCK) };
}

#[cfg(target_os = "linux")]
pub fn return_free_glibc_memory() {
    unsafe { libc::malloc_trim(0) };
}
