use std::time::Duration;

use bilibili_api::Mode;
use bilibili_api::danmaku::{segment, segment_of};

fn varint(mut value: u64, out: &mut Vec<u8>) {
    while value >= 0x80 {
        out.push((value as u8) | 0x80);
        value >>= 7;
    }
    out.push(value as u8);
}

fn number(tag: u32, value: u64, out: &mut Vec<u8>) {
    varint(u64::from(tag << 3), out);
    varint(value, out);
}

fn bytes(tag: u32, value: &[u8], out: &mut Vec<u8>) {
    varint(u64::from(tag << 3 | 2), out);
    varint(value.len() as u64, out);
    out.extend_from_slice(value);
}

fn element(id: u64, at_ms: u64, mode: u64, text: &str, attr: u64) -> Vec<u8> {
    let mut out = Vec::new();
    number(1, id, &mut out);
    number(2, at_ms, &mut out);
    number(3, mode, &mut out);
    number(4, 25, &mut out);
    number(5, 0xFF_FF00, &mut out);
    bytes(6, b"a1b2", &mut out);
    bytes(7, text.as_bytes(), &mut out);
    number(8, 1_700_000_000, &mut out);
    number(9, 7, &mut out);
    number(13, attr, &mut out);
    out
}

#[test]
fn segments_decode_sorted_by_time() {
    let mut reply = Vec::new();
    bytes(1, &element(2, 9_000, 5, "top", 0), &mut reply);
    bytes(1, &element(1, 1_500, 1, "scroll", 4), &mut reply);
    bytes(1, &element(3, 2_000, 1, "   ", 0), &mut reply);
    let danmaku = segment(&reply).expect("the segment decodes");
    assert_eq!(danmaku.len(), 2);
    assert_eq!(danmaku[0].text, "scroll");
    assert_eq!(danmaku[0].at, Duration::from_millis(1_500));
    assert_eq!(danmaku[0].mode, Mode::Scroll);
    assert!(danmaku[0].highlighted);
    assert_eq!(danmaku[0].color, 0xFF_FF00);
    assert_eq!(danmaku[1].mode, Mode::Top);
    assert_eq!(danmaku[1].weight, 7);
}

#[test]
fn moments_map_to_six_minute_segments() {
    assert_eq!(segment_of(Duration::ZERO), 1);
    assert_eq!(segment_of(Duration::from_secs(359)), 1);
    assert_eq!(segment_of(Duration::from_secs(360)), 2);
}
