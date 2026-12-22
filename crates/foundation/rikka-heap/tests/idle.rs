use std::hint::black_box;
use std::time::Duration;

const MIB: usize = 1024 * 1024;

const PURGE_DELAY: Duration = Duration::from_millis(1200);

rikka_heap::global_allocator!();

fn resident() -> usize {
    let status = std::fs::read_to_string("/proc/self/statm").expect("statm");
    let pages: usize = status
        .split_whitespace()
        .nth(1)
        .and_then(|pages| pages.parse().ok())
        .expect("resident pages");
    pages * 4096
}

#[test]
fn a_large_freed_buffer_leaves_an_idle_program() {
    let start = resident();
    for size in [8, 33, 64] {
        drop(black_box(vec![1_u8; size * MIB]));
    }
    std::thread::sleep(PURGE_DELAY);

    rikka_heap::return_free_rust_memory();
    let returned = resident().saturating_sub(start);

    assert!(returned < 4 * MIB, "{} MiB stayed", returned / MIB);
}
