use discord_core::VideoCodec;
use discord_rtp::{depacketize, packetize_h264};

const START: [u8; 4] = [0, 0, 0, 1];

fn annex_b(units: &[&[u8]]) -> Vec<u8> {
    units
        .iter()
        .flat_map(|unit| START.iter().chain(unit.iter()))
        .copied()
        .collect()
}

fn slice(kind: u8, len: usize) -> Vec<u8> {
    std::iter::once(kind)
        .chain((1..len).map(|index| (index % 251) as u8 + 1))
        .collect()
}

fn depacketized(payloads: &[Vec<u8>]) -> Option<Vec<u8>> {
    let borrowed: Vec<&[u8]> = payloads.iter().map(Vec::as_slice).collect();
    depacketize(VideoCodec::H264, &borrowed)
}

#[test]
fn mixed_frame_round_trips() {
    let big = slice(0x41, 2500);
    let small = slice(0x41, 40);
    let frame = annex_b(&[&small, &big, &small, &small]);
    let payloads = packetize_h264(&frame);
    assert_eq!(payloads.len(), 5);
    assert_eq!(depacketized(&payloads), Some(frame));
}

#[test]
fn malformed_payloads_do_not_depacketize() {
    for payload in [vec![], vec![0x7C], vec![0x78, 0, 9, 0x67], vec![0x1E, 1]] {
        assert_eq!(
            depacketized(std::slice::from_ref(&payload)),
            None,
            "{payload:?}"
        );
    }
}
