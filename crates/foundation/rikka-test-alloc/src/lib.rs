use std::alloc::{GlobalAlloc, Layout, System};
use std::cell::Cell;

struct Counting;

#[global_allocator]
static ALLOCATOR: Counting = Counting;

thread_local! {
    static COUNTED: Cell<Option<Usage>> = const { Cell::new(None) };
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Usage {
    pub allocations: u64,
    pub deallocations: u64,
}

impl Usage {
    pub const NONE: Usage = Usage {
        allocations: 0,
        deallocations: 0,
    };
}

fn note(change: impl FnOnce(&mut Usage)) {
    if let Ok(Some(mut usage)) = COUNTED.try_with(Cell::get) {
        change(&mut usage);
        COUNTED.set(Some(usage));
    }
}

unsafe impl GlobalAlloc for Counting {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        note(|usage| usage.allocations += 1);
        unsafe { System.alloc(layout) }
    }

    unsafe fn alloc_zeroed(&self, layout: Layout) -> *mut u8 {
        note(|usage| usage.allocations += 1);
        unsafe { System.alloc_zeroed(layout) }
    }

    unsafe fn dealloc(&self, pointer: *mut u8, layout: Layout) {
        note(|usage| usage.deallocations += 1);
        unsafe { System.dealloc(pointer, layout) }
    }

    unsafe fn realloc(&self, pointer: *mut u8, layout: Layout, size: usize) -> *mut u8 {
        note(|usage| usage.allocations += 1);
        unsafe { System.realloc(pointer, layout, size) }
    }
}

pub fn measure<T>(run: impl FnOnce() -> T) -> (T, Usage) {
    let outer = COUNTED.replace(Some(Usage::NONE));
    let result = run();
    let usage = COUNTED.replace(outer).unwrap_or_default();
    (result, usage)
}
