use std::time::Instant;

use rikka_worker::{terminated, termination, wait_readable};
use rustix::process::{Signal, getpid, kill_process};

#[test]
fn a_request_to_end_is_told_and_stays_told() {
    let asked = termination().unwrap();
    assert!(!wait_readable(asked, Some(Instant::now())).unwrap());

    kill_process(getpid(), Signal::TERM).unwrap();
    for _ in 0..2 {
        assert!(wait_readable(asked, None).unwrap());
    }
    assert!(wait_readable(termination().unwrap(), Some(Instant::now())).unwrap());
}

#[test]
fn a_task_waits_for_the_request_to_end() {
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .unwrap();
    runtime.block_on(async {
        let mut ending = std::pin::pin!(terminated());
        tokio::select! {
            biased;
            () = &mut ending => panic!("nobody asked"),
            () = tokio::task::yield_now() => {}
        }
        kill_process(getpid(), Signal::TERM).unwrap();
        ending.await;
    });
}
