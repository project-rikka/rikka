use std::collections::VecDeque;
use std::io;
use std::sync::Arc;
use std::sync::mpsc::{Receiver, channel};
use std::thread;
use std::time::Duration;

use rikka_sync::{IDLE_TIMEOUT, WorkQueue};

const MOST: usize = 2;

const PATIENCE: Duration = Duration::from_secs(5);

type Job = Box<dyn FnOnce() + Send>;

type Queue = Arc<WorkQueue<VecDeque<Job>>>;

fn submit(queue: &Queue, job: impl FnOnce() + Send + 'static) {
    queue
        .submit(
            MOST,
            |jobs| jobs.push_back(Box::new(job)),
            || {
                let queue = Arc::clone(queue);
                thread::Builder::new()
                    .spawn(move || queue.serve(|job: Job| job()))
                    .map(drop)
            },
        )
        .expect("a thread starts");
}

fn answered(queue: &Queue) -> Receiver<()> {
    let (done, answer) = channel();
    submit(queue, move || done.send(()).expect("test waits"));
    answer
}

#[test]
fn blocked_threads_get_company_up_to_the_limit() {
    let queue = Queue::default();
    let (release, held) = channel::<()>();
    submit(&queue, move || held.recv().unwrap_or_default());
    answered(&queue)
        .recv_timeout(PATIENCE)
        .expect("a second thread runs it");
    for _ in 0..8 {
        submit(&queue, || {});
    }
    assert!(queue.threads() <= MOST);
    drop(release);
}

#[test]
fn idle_threads_end_and_work_starts_them_again() {
    let queue = Queue::default();
    answered(&queue).recv_timeout(PATIENCE).expect("first job");
    assert_eq!(queue.threads(), 1);

    thread::sleep(IDLE_TIMEOUT + Duration::from_secs(1));
    assert_eq!(queue.threads(), 0);

    answered(&queue).recv_timeout(PATIENCE).expect("later job");
    assert_eq!(queue.threads(), 1);
}

#[test]
fn jobs_behind_panicking_ones_still_run() {
    let queue = Queue::default();
    for _ in 0..MOST * 2 {
        submit(&queue, || panic!("expected by the test"));
    }
    answered(&queue)
        .recv_timeout(PATIENCE)
        .expect("the threads go on");
}

#[test]
fn jobs_come_back_when_no_thread_starts() {
    let queue = WorkQueue::new(VecDeque::new());
    let refused = queue
        .submit(
            MOST,
            |jobs| jobs.extend([1, 2, 3]),
            || Err(io::Error::other("no threads")),
        )
        .expect_err("nothing starts");
    assert_eq!(refused.stranded, [1, 2, 3]);
    assert_eq!(queue.threads(), 0);
    assert!(queue.with(|jobs| jobs.is_empty()));
}
