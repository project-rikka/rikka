use std::time::{Duration, Instant};

use discord_core::VideoCodec;
use discord_rtp::{Header, Payload, VideoReceiver, depacketize, parse_rtcp, prepare_h264};
use rikka_test_property::Property;

const LONGEST_PAYLOAD: usize = 48;

#[test]
fn arbitrary_payloads_never_panic() {
    Property::new().cases(2048).check(
        |source| {
            let codec = source.pick(&VideoCodec::ALL);
            let payloads = source.vec(0..=6, |source| source.bytes(0..=LONGEST_PAYLOAD));
            (codec, payloads)
        },
        |(codec, payloads)| {
            let payloads: Vec<&[u8]> = payloads.iter().map(Vec::as_slice).collect();
            let _ = depacketize(codec, &payloads);
        },
    );
}

#[test]
fn arbitrary_packets_never_panic() {
    Property::new().cases(2048).check(
        |source| source.bytes(0..=96),
        |packet| {
            let _ = Header::parse(&packet);
            let _ = parse_rtcp(&packet);
            let _ = prepare_h264(&packet);
        },
    );
}

#[test]
fn arbitrary_arrivals_never_panic() {
    Property::new().cases(512).check(
        |source| {
            let codec = source.pick(&VideoCodec::ALL);
            let start = source.int::<u16>(..);
            let arrivals = source.vec(1..=48, |source| {
                let sequence = match source.below(8) {
                    0 => source.int::<u16>(..),
                    _ => start.wrapping_add(source.int(0..=64_u16)),
                };
                (
                    sequence,
                    source.int(0..=4_u32) * 1500,
                    source.bool(),
                    source.bool(),
                    source.bytes(0..=LONGEST_PAYLOAD),
                )
            });
            (codec, arrivals)
        },
        |(codec, arrivals)| {
            let mut now = Instant::now();
            let mut receiver = VideoReceiver::default();
            receiver.announce(7, Some(8));
            for (sequence, timestamp, marker, repair, payload) in arrivals {
                let kind = match repair {
                    true => Payload::Repair(codec),
                    false => Payload::Video(codec),
                };
                let header = Header {
                    padded: false,
                    marker,
                    payload_type: kind.payload_type(),
                    sequence,
                    timestamp,
                    ssrc: if repair { 8 } else { 7 },
                    clear: 12,
                    extension: 0,
                };
                let _ = receiver.packet(header, kind, payload, now);
                now += Duration::from_millis(7);
                let _ = receiver.feedback(1, now, Duration::from_millis(30));
                let _ = receiver.report(1, now);
            }
        },
    );
}
