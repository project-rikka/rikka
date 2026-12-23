use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};

#[cfg(unix)]
use rikka_picture::consume::ImportedConsumer;
use rikka_picture::consume::{Content, FeedConsumer, on_arrival};
use rikka_picture::{Feed, Waking};
#[cfg(unix)]
use rikka_picture::{ImportedBuffer, ImportedFrame, ImportedPlane};

#[test]
fn a_feed_hands_over_only_its_newest_frame_and_wakes_consumers() {
    let woken = Arc::new(AtomicUsize::new(0));
    let counter = Arc::clone(&woken);
    let wake: Waking = Arc::new(move || {
        counter.fetch_add(1, Ordering::Relaxed);
    });
    on_arrival(&wake);
    let feed = Feed::new();

    feed.show(1, 1, vec![1, 2, 3, 4]);
    feed.show(2, 1, vec![5, 6, 7, 8, 9, 10, 11, 12]);
    feed.show(1, 1, vec![0; 3]);

    assert!(woken.load(Ordering::Relaxed) >= 2);
    let arrival = feed.take().expect("a frame waits");
    assert_eq!((arrival.width, arrival.height), (2, 1));
    assert!(matches!(arrival.content, Content::Pixels(ref pixels) if pixels[0] == 5));
    assert!(feed.take().is_none());
}

#[cfg(unix)]
fn frame(buffer: u64) -> ImportedFrame {
    ImportedFrame {
        buffer,
        width: 2,
        height: 2,
        fourcc: 0,
        modifier: 0,
        planes: vec![ImportedPlane {
            fd: std::fs::File::open("/dev/null").unwrap().into(),
            offset: 0,
            stride: 8,
        }],
        lease: None,
        damage: None,
        pulse: None,
    }
}

#[cfg(unix)]
#[test]
fn a_hidden_frame_is_needed_until_something_replaces_it() {
    let producer = ImportedBuffer::new();
    let display = producer.clone();
    producer.show(frame(1));
    assert!(display.take().is_some());
    assert!(display.needs_hidden_frame(), "a still picture is lost");

    producer.keep_hidden(false);
    assert!(!display.needs_hidden_frame(), "the producer draws it anew");
    producer.keep_hidden(true);

    producer.show(frame(2));
    assert!(!display.needs_hidden_frame(), "a newer frame waits");
    assert!(display.take().is_some());
    assert!(display.needs_hidden_frame());

    drop(producer);
    assert!(!display.needs_hidden_frame(), "nobody can show it again");
}
