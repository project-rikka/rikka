use rikka_remote_wire::{
    Arrival, AudioPacket, ClientDatagram, DELTA_UNIT_US, DecodeError, Feedback, FrameFlags,
    InputAck, NO_FRAME, ServerDatagram, VIDEO_HEADER_BYTES, VideoShard, encode_input_ack,
    encode_padding, encode_pointer,
};
use rikka_test_property::{Source, check};

use crate::input::input;

#[test]
fn video_shards_follow_the_documented_layout() {
    let shard = VideoShard {
        seq: 0x0102_0304,
        stream: 0x0506,
        frame: 0x0708_090A,
        reference: 0x0B0C_0D0E,
        flags: FrameFlags {
            intra: true,
            repeat: false,
        },
        capture_us: 0x1112_1314,
        frame_bytes: 0x2122_2324,
        block_offset: 0x3132_3334,
        block: 0x4142,
        blocks: 0x5152,
        data_shards: 0x61,
        parity_shards: 0x62,
        shard: 0x63,
        payload: &[0xAA, 0xBB],
    };
    let mut bytes = Vec::new();
    shard.encode(&mut bytes);
    let expected: Vec<u8> = [
        &[0x01][..],
        &[0x04, 0x03, 0x02, 0x01],
        &[0x06, 0x05],
        &[0x0A, 0x09, 0x08, 0x07],
        &[0x0E, 0x0D, 0x0C, 0x0B],
        &[0x01],
        &[0x14, 0x13, 0x12, 0x11],
        &[0x24, 0x23, 0x22, 0x21],
        &[0x34, 0x33, 0x32, 0x31],
        &[0x42, 0x41],
        &[0x52, 0x51],
        &[0x61, 0x62, 0x63, 0x00],
        &[0x02, 0x00],
        &[0xAA, 0xBB],
    ]
    .concat();
    assert_eq!(bytes, expected);
    assert_eq!(bytes.len(), VIDEO_HEADER_BYTES + 2);
}

#[derive(Debug)]
struct Shard {
    numbers: [u32; 6],
    stream: u16,
    flags: FrameFlags,
    block: u16,
    blocks: u16,
    data_shards: u8,
    parity_shards: u8,
    shard: u8,
    payload: Vec<u8>,
}

impl Shard {
    fn view(&self) -> VideoShard<'_> {
        let [seq, frame, reference, capture_us, frame_bytes, block_offset] = self.numbers;
        VideoShard {
            seq,
            stream: self.stream,
            frame,
            reference,
            flags: self.flags,
            capture_us,
            frame_bytes,
            block_offset,
            block: self.block,
            blocks: self.blocks,
            data_shards: self.data_shards,
            parity_shards: self.parity_shards,
            shard: self.shard,
            payload: &self.payload,
        }
    }

    fn is_valid(&self) -> bool {
        let shards = u16::from(self.data_shards) + u16::from(self.parity_shards);
        let [.., frame_bytes, block_offset] = self.numbers;
        self.data_shards != 0
            && shards <= 255
            && u16::from(self.shard) < shards
            && self.blocks != 0
            && self.block < self.blocks
            && block_offset < frame_bytes.max(1)
    }
}

fn small<T: rikka_test_property::Int>(source: &mut Source, near: std::ops::RangeInclusive<T>) -> T {
    match source.chance(0.8) {
        true => source.int(near),
        false => source.int(..),
    }
}

fn shard(source: &mut Source) -> Shard {
    Shard {
        numbers: [
            source.int(..),
            source.int(..),
            source.int(..),
            source.int(..),
            small(source, 0..=10),
            small(source, 0..=10),
        ],
        stream: source.int(..),
        flags: FrameFlags {
            intra: source.bool(),
            repeat: source.bool(),
        },
        block: small(source, 0..=4),
        blocks: small(source, 0..=4),
        data_shards: small(source, 0..=8),
        parity_shards: small(source, 0..=8),
        shard: small(source, 0..=16),
        payload: source.bytes(0..=64),
    }
}

#[test]
fn video_shards_round_trip_exactly_when_they_lie_inside_their_block() {
    check(shard, |shard| {
        let mut bytes = Vec::new();
        shard.view().encode(&mut bytes);
        assert_eq!(bytes.len(), VIDEO_HEADER_BYTES + shard.payload.len());
        match ServerDatagram::decode(&bytes) {
            Ok(decoded) => {
                assert!(shard.is_valid(), "an invalid shard decoded");
                assert_eq!(decoded, ServerDatagram::Video(shard.view()));
            }
            Err(DecodeError::InvalidValue { .. }) => assert!(!shard.is_valid()),
            Err(error) => panic!("unexpected {error}"),
        }
    });
}

#[derive(Debug)]
enum Other {
    Audio {
        seq: u32,
        timestamp: u32,
        primary: Vec<u8>,
        previous: Option<Vec<u8>>,
    },
    Padding {
        seq: u32,
        bytes: usize,
    },
    Pointer {
        seq: u32,
        x: i32,
        y: i32,
    },
    InputAck {
        seq: u32,
        ack: InputAck,
    },
}

#[test]
fn audio_padding_pointer_and_input_ack_datagrams_round_trip() {
    check(
        |source| match source.below(4) {
            0 => Other::Audio {
                seq: source.int(..),
                timestamp: source.int(..),
                primary: source.bytes(0..=64),
                previous: source.bool().then(|| source.bytes(0..=64)),
            },
            1 => Other::Padding {
                seq: source.int(..),
                bytes: source.int(0..=1500),
            },
            2 => Other::Pointer {
                seq: source.int(..),
                x: source.int(..),
                y: source.int(..),
            },
            _ => Other::InputAck {
                seq: source.int(..),
                ack: InputAck {
                    input: source.int(..),
                    next_event: source.int(..),
                },
            },
        },
        |datagram| {
            let mut bytes = Vec::new();
            let expected = match &datagram {
                Other::Audio {
                    seq,
                    timestamp,
                    primary,
                    previous,
                } => {
                    let packet = AudioPacket {
                        seq: *seq,
                        timestamp: *timestamp,
                        primary,
                        previous: previous.as_deref(),
                    };
                    packet.encode(&mut bytes);
                    ServerDatagram::Audio(packet)
                }
                Other::Padding { seq, bytes: length } => {
                    encode_padding(*seq, *length, &mut bytes);
                    assert_eq!(bytes.len(), (*length).max(5));
                    ServerDatagram::Padding { seq: *seq }
                }
                Other::Pointer { seq, x, y } => {
                    encode_pointer(*seq, *x, *y, &mut bytes);
                    ServerDatagram::Pointer {
                        seq: *seq,
                        x: *x,
                        y: *y,
                    }
                }
                Other::InputAck { seq, ack } => {
                    encode_input_ack(*seq, *ack, &mut bytes);
                    ServerDatagram::InputAck {
                        seq: *seq,
                        ack: *ack,
                    }
                }
            };
            assert_eq!(ServerDatagram::decode(&bytes), Ok(expected));
            assert_eq!(
                expected.seq(),
                ServerDatagram::decode(&bytes).unwrap().seq()
            );
        },
    );
}

fn feedback(source: &mut Source) -> Feedback {
    let base_seq: u32 = source.int(..);
    let count = source.int(0..=40u16);
    let indices: Vec<u16> = source.subsequence(&(0..count).collect::<Vec<_>>());
    let mut at: u32 = source.int(..);
    let arrivals = indices
        .iter()
        .enumerate()
        .map(|(position, index)| {
            if position > 0 {
                let units = i32::from(source.int::<i16>(..));
                at = at.wrapping_add((units * DELTA_UNIT_US as i32) as u32);
            }
            Arrival {
                seq: base_seq.wrapping_add(u32::from(*index)),
                at_us: at,
            }
        })
        .collect();
    Feedback {
        base_seq,
        count,
        arrivals,
        stream: source.int(..),
        good: source.bool().then(|| source.int(..NO_FRAME)),
        lost: source.vec(0..=6, |source| source.int(..)),
        decoding_us: source.int(..),
    }
}

#[test]
fn feedback_round_trips_in_its_announced_size() {
    check(feedback, |feedback| {
        let announced = Feedback::bytes_for(
            usize::from(feedback.count),
            feedback.arrivals.len(),
            feedback.lost.len(),
        );
        let datagram = ClientDatagram::Feedback(feedback);
        let mut bytes = Vec::new();
        datagram.encode(&mut bytes);
        assert_eq!(bytes.len(), announced);
        assert_eq!(ClientDatagram::decode(&bytes), Ok(datagram));
    });
}

#[test]
fn mutated_datagrams_never_panic() {
    check(
        |source| {
            let mut bytes = Vec::new();
            match source.below(4) {
                0 => shard(source).view().encode(&mut bytes),
                1 => ClientDatagram::Feedback(feedback(source)).encode(&mut bytes),
                2 => ClientDatagram::Input(input(source)).encode(&mut bytes),
                _ => encode_pointer(source.int(..), source.int(..), source.int(..), &mut bytes),
            }
            source.mutate(&bytes)
        },
        |bytes| {
            let _ = ServerDatagram::decode(&bytes);
            let _ = ClientDatagram::decode(&bytes);
        },
    );
}
