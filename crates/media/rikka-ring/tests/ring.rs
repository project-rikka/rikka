#[test]
fn slices_keep_order_across_the_wrap() {
    let (mut producer, mut consumer) = rikka_ring::channel::<u32>(8);
    let mut next = 0;
    let mut expected = 0;
    let mut out = [0; 5];
    for _ in 0..20 {
        let chunk: Vec<u32> = (next..next + 5).collect();
        next += producer.push_slice(&chunk) as u32;
        let popped = consumer.pop_slice(&mut out);
        for value in &out[..popped] {
            assert_eq!(*value, expected);
            expected += 1;
        }
    }
    assert!(expected > 50);
    assert_eq!(producer.position(), u64::from(next));
}

#[test]
fn reads_stop_at_a_bound_and_skip_forward() {
    let (mut producer, mut consumer) = rikka_ring::channel::<u8>(16);
    assert_eq!(producer.push_slice(&[1, 2, 3, 4, 5, 6]), 6);
    let mut out = [0; 6];

    assert_eq!(consumer.pop_slice_before(&mut out, 2), 2);
    assert_eq!(out[..2], [1, 2]);

    consumer.skip_to(4);
    assert_eq!(consumer.position(), 4);
    consumer.skip_to(1);
    assert_eq!(consumer.position(), 4);
    consumer.skip_to(100);
    assert_eq!(consumer.position(), 6);

    assert_eq!(producer.push_slice(&[7]), 1);
    assert_eq!(consumer.pop_slice(&mut out), 1);
    assert_eq!(out[0], 7);
    assert!(consumer.is_empty());
}

#[test]
fn full_ring_refuses_more() {
    let (mut producer, consumer) = rikka_ring::channel::<u8>(4);
    assert_eq!(producer.push_slice(&[0; 9]), 4);
    assert_eq!(producer.free(), 0);
    assert_eq!(producer.push(1), Err(1));
    assert_eq!(consumer.len(), 4);
}

#[test]
fn both_sides_see_each_others_progress() {
    let (mut producer, mut consumer) = rikka_ring::channel::<u8>(4);
    assert_eq!(producer.push_slice(&[1, 2, 3, 4]), 4);
    assert_eq!(producer.free(), 0);
    let mut out = [0; 3];
    assert_eq!(consumer.pop_slice(&mut out), 3);
    assert_eq!(producer.free(), 3);
    assert_eq!(producer.push_slice(&[5, 6, 7, 8]), 3);
    assert_eq!(consumer.len(), 4);
    consumer.clear();
    assert_eq!(producer.len(), 0);
    assert_eq!(producer.push(9), Ok(()));
    assert_eq!(consumer.pop(), Some(9));
}

#[test]
fn threads_stream_every_item_in_order_across_wraps() {
    const ITEMS: u32 = 200_000;
    let (mut producer, mut consumer) = rikka_ring::channel::<u32>(64);
    let sender = std::thread::spawn(move || {
        let mut next = 0;
        let mut chunk = Vec::new();
        while next < ITEMS {
            let size = 1 + (next % 37) as usize;
            chunk.clear();
            chunk.extend(next..(next + size as u32).min(ITEMS));
            next += producer.push_slice(&chunk) as u32;
            if next < ITEMS && producer.push(next).is_ok() {
                next += 1;
            }
        }
    });
    let mut expected = 0;
    let mut out = [0; 23];
    while expected < ITEMS {
        let popped = consumer.pop_slice(&mut out[..1 + (expected % 23) as usize]);
        for value in &out[..popped] {
            assert_eq!(*value, expected);
            expected += 1;
        }
        if let Some(value) = consumer.pop() {
            assert_eq!(value, expected);
            expected += 1;
        }
    }
    sender.join().unwrap();
    assert!(consumer.is_empty());
}
