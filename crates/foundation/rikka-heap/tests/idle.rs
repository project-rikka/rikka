use std::hint::black_box;
use std::sync::mpsc::channel;
use std::time::Duration;

const MIB: usize = 1024 * 1024;

const PURGE_DELAY: Duration = Duration::from_millis(1200);

const SMALL_BLOCK: usize = 512;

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

fn small_blocks(bytes: usize) -> Vec<Box<[u8]>> {
    (0..bytes / SMALL_BLOCK)
        .map(|_| vec![1_u8; SMALL_BLOCK].into_boxed_slice())
        .collect()
}

#[test]
fn a_large_freed_buffer_leaves_a_working_program() {
    let start = resident();
    for size in [8, 33, 64] {
        drop(black_box(vec![1_u8; size * MIB]));
    }
    std::thread::sleep(PURGE_DELAY);

    rikka_heap::return_free_rust_memory();
    let returned = resident().saturating_sub(start);

    assert!(returned < 4 * MIB, "{} MiB stayed", returned / MIB);
}

#[test]
fn results_of_an_idle_worker_leave_a_resting_program() {
    let start = resident();
    let (made, results) = channel();
    let (finish, finished) = channel::<()>();
    let producer = std::thread::spawn(move || {
        made.send(small_blocks(64 * MIB)).expect("receiver waits");
        rikka_heap::release_thread_memory();
        let _ = finished.recv();
        drop(black_box(small_blocks(MIB)));
    });
    let blocks = results.recv().expect("producer sends");
    assert!(resident() > start + 48 * MIB);

    drop(black_box(blocks));
    rikka_heap::return_free_memory();
    let stayed = resident().saturating_sub(start);

    assert!(stayed < 8 * MIB, "{} MiB stayed", stayed / MIB);
    drop(finish);
    producer
        .join()
        .expect("worker allocates again after releasing");
}
