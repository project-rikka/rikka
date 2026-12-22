use std::time::{Duration, Instant};

use rikka_rate_control::{History, Sent};
use rikka_remote_link::{
    Assembler, FeedbackBuilder, FrameReport, Packetizer, REORDER_GRACE, SHARD_SILENCE, VideoFrame,
    acknowledgement,
};
use rikka_remote_wire::{FrameFlags, ServerDatagram};

const DATAGRAM: usize = 1200;

fn frame(number: u32, reference: u32, bytes: usize) -> VideoFrame {
    VideoFrame {
        stream: 1,
        frame: number,
        reference,
        flags: FrameFlags {
            intra: number == reference,
            repeat: false,
        },
        capture_us: number * 16_667,
        data: (0..bytes)
            .map(|index| (index * 7 + number as usize) as u8)
            .collect(),
    }
}

fn shards(frame: &VideoFrame, protection: f64) -> Vec<Vec<u8>> {
    let mut out = Vec::new();
    Packetizer::new()
        .packetize(frame, DATAGRAM, protection, &mut out)
        .unwrap();
    out
}

fn push(assembler: &mut Assembler, datagram: &[u8], now: Instant) -> Option<VideoFrame> {
    let ServerDatagram::Video(shard) = ServerDatagram::decode(datagram).unwrap() else {
        panic!("the packetizer made something other than a video shard");
    };
    assembler.push(&shard, now)
}

#[test]
fn frames_survive_losses_within_their_protection() {
    let now = Instant::now();
    for bytes in [1, 900, 1162, 50_000, 400_000] {
        let original = frame(0, 0, bytes);
        let datagrams = shards(&original, 0.25);
        assert!(datagrams.iter().all(|datagram| datagram.len() <= DATAGRAM));
        let mut assembler = Assembler::new();
        let mut restored = None;
        for (index, datagram) in datagrams.iter().enumerate() {
            if index % 5 == 1 {
                continue;
            }
            if let Some(done) = push(&mut assembler, datagram, now) {
                restored = Some(done);
            }
        }
        assert_eq!(restored.as_ref(), Some(&original), "{bytes} bytes");
    }
}

#[test]
fn unrecoverable_frames_are_reported_lost() {
    let start = Instant::now();
    let mut assembler = Assembler::new();
    let first = shards(&frame(0, 0, 20_000), 0.1);
    for datagram in first.iter().skip(5) {
        assert_eq!(push(&mut assembler, datagram, start), None);
    }
    for datagram in &shards(&frame(2, 1, 3000), 0.1) {
        push(&mut assembler, datagram, start);
    }
    assert_eq!(assembler.expire(start), Vec::<u32>::new());
    assert_eq!(assembler.expire(start + REORDER_GRACE), vec![0, 1]);
    assert_eq!(assembler.next_deadline(), None);

    let mut overtaken = Assembler::new();
    for datagram in shards(&frame(0, 0, 20_000), 0.0).iter().skip(1) {
        push(&mut overtaken, datagram, start);
    }
    let later = shards(&frame(1, 0, 20_000), 0.0);
    assert_eq!(push(&mut overtaken, &later[0], start), None);
    assert_eq!(overtaken.next_deadline(), Some(start + REORDER_GRACE));
    assert_eq!(
        overtaken.expire(start + REORDER_GRACE),
        vec![0],
        "the first shard of the next frame gives a frame up, not its last"
    );
    let completed = later[1..]
        .iter()
        .find_map(|datagram| push(&mut overtaken, datagram, start + REORDER_GRACE));
    assert_eq!(completed.map(|frame| frame.frame), Some(1));
    assert_eq!(overtaken.next_deadline(), None);

    let mut silent = Assembler::new();
    for datagram in shards(&frame(5, 5, 20_000), 0.0).iter().skip(1) {
        push(&mut silent, datagram, start);
    }
    assert_eq!(silent.expire(start + SHARD_SILENCE), vec![5]);
}

#[test]
fn feedback_falls_silent_once_the_last_state_was_repeated() {
    let start = Instant::now();
    let mut builder = FeedbackBuilder::new(start);
    let mut reports = 0;
    builder.received(7, start);
    while builder.is_due() {
        builder.build(FrameReport::default(), 1100);
        reports += 1;
        assert!(reports < 10, "an idle viewer keeps talking");
    }
    assert!(reports > 1, "one lost report must not hide the last state");
    builder.lost_frame(0, 3);
    assert!(builder.is_due());
}

#[test]
fn feedback_reports_every_sent_datagram() {
    let start = Instant::now();
    let mut history = History::new();
    let mut builder = FeedbackBuilder::new(start);
    for seq in 0..2000_u32 {
        let at = start + Duration::from_micros(u64::from(seq) * 100);
        history.sent(Sent {
            seq,
            at,
            bytes: 1200,
            probe: None,
        });
        if seq % 10 != 3 {
            builder.received(seq, at + Duration::from_millis(20));
        }
    }
    builder.lost_frame(2, 7);
    builder.lost_frame(1, 6);
    let feedbacks = builder.build(
        FrameReport {
            stream: 2,
            good: Some(9),
            decoding_us: 1500,
        },
        1100,
    );
    assert!(feedbacks.len() > 1);
    let mut results = Vec::new();
    for feedback in &feedbacks {
        assert_eq!(
            (feedback.stream, feedback.good, feedback.decoding_us),
            (2, Some(9), 1500)
        );
        assert_eq!(feedback.lost, vec![7]);
        results.extend(history.acknowledge(acknowledgement(feedback)));
    }
    assert_eq!(results.len(), 2000);
    for (seq, result) in results.iter().enumerate() {
        assert_eq!(result.sent.seq, seq as u32);
        assert_eq!(result.arrival_us.is_none(), seq % 10 == 3, "seq {seq}");
    }
    let delays: Vec<i64> = results
        .iter()
        .filter_map(|result| {
            let sent = result.sent.at.duration_since(start).as_micros() as i64;
            result.arrival_us.map(|arrival| arrival - sent)
        })
        .collect();
    assert!(delays.iter().all(|delay| (delay - 20_000).abs() <= 25));
}
