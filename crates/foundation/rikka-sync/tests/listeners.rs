use std::sync::Arc;
use std::sync::atomic::{AtomicU32, Ordering};

use rikka_sync::{Listener, Listeners};

#[test]
fn tells_only_listeners_that_are_kept_alive() {
    let listeners = Listeners::<u32>::new();
    let total = Arc::new(AtomicU32::new(0));
    let sum = Arc::clone(&total);
    let kept: Arc<Listener<u32>> = Arc::new(move |event| {
        sum.fetch_add(event, Ordering::Relaxed);
    });
    let dropped: Arc<Listener<u32>> = Arc::new(|_| panic!("a dropped listener was called"));
    listeners.add(&kept);
    listeners.add(&dropped);
    assert!(listeners.is_heard());

    drop(dropped);
    listeners.tell(3);
    listeners.tell(4);
    assert_eq!(total.load(Ordering::Relaxed), 7);

    drop(kept);
    assert!(!listeners.is_heard());
    listeners.tell(5);
    assert_eq!(total.load(Ordering::Relaxed), 7);
}
