#[cfg(not(feature = "system"))]
mod rust_heap;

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
/// The heap otherwise does so only when a later allocation frees another page, so call it now
/// and then while a program works.
pub fn return_free_rust_memory() {
    #[cfg(not(feature = "system"))]
    rust_heap::collect(false);
}

/// Hands every free page of the Rust heap and of the C heap back to the operating system.
///
/// It costs a few milliseconds and makes the next allocations fault their pages in again, so
/// call it once a program comes to rest.
pub fn return_free_memory() {
    #[cfg(not(feature = "system"))]
    rust_heap::collect(true);
    #[cfg(target_os = "linux")]
    return_free_glibc_memory();
}

/// Gives up the Rust heap pages this thread allocates from.
///
/// A page belongs to the thread that allocated it, and blocks other threads free in it stay
/// unusable until that thread allocates again. A worker that hands its results to others calls
/// this before it waits for more work, so that the last block freed in a page frees the page.
/// Never call it on the main thread.
pub fn release_thread_memory() {
    #[cfg(not(feature = "system"))]
    rust_heap::release_thread();
}

#[cfg(target_os = "linux")]
pub fn return_large_glibc_blocks() {
    unsafe { libc::mallopt(libc::M_MMAP_THRESHOLD, LARGEST_POOLED_BLOCK) };
}

#[cfg(target_os = "linux")]
pub fn return_free_glibc_memory() {
    unsafe { libc::malloc_trim(0) };
}
