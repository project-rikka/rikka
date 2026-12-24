use std::time::{Duration, Instant};

use rikka_remote_link::Assembler;
use rikka_remote_wire::{FrameFlags, VideoShard};
use rikka_test_property::Property;

#[derive(Clone, Debug)]
struct Shard {
    stream: u16,
    frame: u32,
    frame_bytes: u32,
    block_offset: u32,
    blocks: u16,
    block: u16,
    data_shards: u8,
    parity_shards: u8,
    shard: u8,
    payload: Vec<u8>,
}

#[test]
fn inconsistent_shards_never_panic() {
    Property::new().cases(2048).check(
        |source| {
            source.vec(1..=64, |source| {
                let frame_bytes = source.int(0..=96_u32);
                let blocks = source.int(1..=3_u16);
                let data_shards = source.int(1..=4_u8);
                let parity_shards = source.int(0..=3_u8);
                Shard {
                    stream: source.int(0..=2_u16),
                    frame: source.int(0..=6_u32),
                    frame_bytes,
                    block_offset: source.int(0..=frame_bytes.saturating_sub(1)),
                    blocks,
                    block: source.int(0..=blocks - 1),
                    data_shards,
                    parity_shards,
                    shard: source.int(0..=data_shards + parity_shards - 1),
                    payload: source.bytes(0..=24),
                }
            })
        },
        |shards| {
            let mut now = Instant::now();
            let mut assembler = Assembler::new();
            for (seq, shard) in shards.iter().enumerate() {
                let _ = assembler.push(
                    &VideoShard {
                        seq: seq as u32,
                        stream: shard.stream,
                        frame: shard.frame,
                        reference: shard.frame,
                        flags: FrameFlags::default(),
                        capture_us: 0,
                        frame_bytes: shard.frame_bytes,
                        block_offset: shard.block_offset,
                        block: shard.block,
                        blocks: shard.blocks,
                        data_shards: shard.data_shards,
                        parity_shards: shard.parity_shards,
                        shard: shard.shard,
                        payload: &shard.payload,
                    },
                    now,
                );
                now += Duration::from_millis(1);
                let _ = assembler.expire(now);
                let _ = assembler.next_deadline();
            }
        },
    );
}
