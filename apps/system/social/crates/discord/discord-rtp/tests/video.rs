use std::time::{Duration, Instant};

use discord_core::VideoCodec;
use discord_rtp::{Header, Payload, Plain, VideoReceiver, VideoSender, packetize_h264};

const SOURCE: u32 = 0x5000;
const REPAIR: u32 = 0x5001;

fn wire(plain: &Plain) -> (Header, Vec<u8>) {
    let packet = plain.packet(0);
    let header = Header::parse(&packet).unwrap();
    (header, packet[header.clear + header.extension..].to_vec())
}

#[test]
fn sent_h264_frames_reassemble() {
    let start = Instant::now();
    let mut sender = VideoSender::new(SOURCE, REPAIR);
    let mut receiver = VideoReceiver::default();
    receiver.announce(SOURCE, Some(REPAIR));
    let mut frame = vec![0, 0, 0, 1, 0x65];
    frame.extend((0..2600).map(|index| (index % 200) as u8 + 1));
    let mut arrived = Vec::new();
    for (index, captured) in [Duration::ZERO, Duration::from_millis(33)]
        .into_iter()
        .enumerate()
    {
        let plains = sender.frame(packetize_h264(&frame), captured);
        assert_eq!(plains.len(), 3);
        for plain in &plains {
            let (header, payload) = wire(plain);
            assert_eq!(header.payload_type, 101);
            let kind = Payload::from_type(header.payload_type).unwrap();
            arrived.extend(receiver.packet(header, kind, payload, start));
        }
        assert_eq!(arrived.len(), index, "frame {index}");
    }
    assert_eq!(arrived[0].frame.data, frame);
    assert!(arrived[0].frame.keyframe);
    assert_eq!(arrived[0].codec, VideoCodec::H264);
}
