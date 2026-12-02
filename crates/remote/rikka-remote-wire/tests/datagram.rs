use rikka_remote_wire::{
    AudioPacket, FrameFlags, ServerDatagram, VIDEO_HEADER_BYTES, VideoShard, encode_padding,
    encode_pointer,
};

#[test]
fn video_shards_follow_the_documented_layout() {
    let shard = VideoShard {
        seq: 0x0102_0304,
        stream: 0x0506,
        frame: 0x0708_090A,
        reference: 0x0B0C_0D0E,
        flags: FrameFlags {
            intra: true,
            refinement: false,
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

#[test]
fn server_datagrams_round_trip() {
    let video = VideoShard {
        seq: 4,
        stream: 1,
        frame: 10,
        reference: 9,
        flags: FrameFlags {
            intra: false,
            refinement: true,
        },
        capture_us: 99,
        frame_bytes: 3000,
        block_offset: 0,
        block: 0,
        blocks: 1,
        data_shards: 3,
        parity_shards: 1,
        shard: 3,
        payload: &[1; 1000],
    };
    let mut bytes = Vec::new();
    video.encode(&mut bytes);
    assert_eq!(
        ServerDatagram::decode(&bytes),
        Ok(ServerDatagram::Video(video))
    );

    for previous in [None, Some(&[4_u8, 5][..])] {
        let audio = AudioPacket {
            seq: 5,
            timestamp: 4800,
            primary: &[1, 2, 3],
            previous,
        };
        bytes.clear();
        audio.encode(&mut bytes);
        assert_eq!(
            ServerDatagram::decode(&bytes),
            Ok(ServerDatagram::Audio(audio))
        );
    }

    bytes.clear();
    encode_padding(6, 1200, &mut bytes);
    assert_eq!(bytes.len(), 1200);
    assert_eq!(
        ServerDatagram::decode(&bytes),
        Ok(ServerDatagram::Padding { seq: 6 })
    );

    bytes.clear();
    encode_pointer(7, -3, 1080, &mut bytes);
    assert_eq!(
        ServerDatagram::decode(&bytes),
        Ok(ServerDatagram::Pointer {
            seq: 7,
            x: -3,
            y: 1080
        })
    );
}

#[test]
fn shards_outside_their_block_are_rejected() {
    let mut bytes = Vec::new();
    VideoShard {
        seq: 0,
        stream: 0,
        frame: 0,
        reference: 0,
        flags: FrameFlags::default(),
        capture_us: 0,
        frame_bytes: 10,
        block_offset: 0,
        block: 0,
        blocks: 1,
        data_shards: 2,
        parity_shards: 1,
        shard: 3,
        payload: &[0; 5],
    }
    .encode(&mut bytes);
    assert!(ServerDatagram::decode(&bytes).is_err());
}
