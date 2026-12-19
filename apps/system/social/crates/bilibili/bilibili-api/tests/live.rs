use std::io::Write;

use bilibili_api::live::{auth_packet, decode, heartbeat_packet};
use bilibili_api::{LiveEvent, Mid, RoomId};
use serde_json::json;

fn packet(version: u16, op: u32, body: &[u8]) -> Vec<u8> {
    let mut bytes = Vec::new();
    bytes.extend_from_slice(&(16 + body.len() as u32).to_be_bytes());
    bytes.extend_from_slice(&16u16.to_be_bytes());
    bytes.extend_from_slice(&version.to_be_bytes());
    bytes.extend_from_slice(&op.to_be_bytes());
    bytes.extend_from_slice(&1u32.to_be_bytes());
    bytes.extend_from_slice(body);
    bytes
}

fn danmaku_message() -> Vec<u8> {
    let message = json!({
        "cmd": "DANMU_MSG:4:0:2:2:2:0",
        "info": [
            [0, 1, 25, 16_711_680, 1_700_000_000_000_u64, 0, 0, "5a1f", 0, 0, 0, "", 0, "{}"],
            "hello",
            [123, "alice", 0, 0, 0, 10000, 1, ""],
            [5, "medal", "anchor", 1017]
        ]
    });
    packet(0, 5, message.to_string().as_bytes())
}

fn gift_message() -> Vec<u8> {
    let message = json!({
        "cmd": "SEND_GIFT",
        "data": { "uname": "bob", "giftName": "flower", "num": 3, "action": "投喂" }
    });
    packet(0, 5, message.to_string().as_bytes())
}

fn expected() -> Vec<LiveEvent> {
    vec![
        LiveEvent::Danmaku(bilibili_api::LiveDanmaku {
            uid: Mid::new(123),
            name: "alice".to_owned(),
            text: "hello".to_owned(),
            color: 16_711_680,
            emote: None,
            medal: Some(("medal".to_owned(), 5)),
            at: 1_700_000_000_000,
        }),
        LiveEvent::Gift {
            name: "bob".to_owned(),
            gift: "flower".to_owned(),
            count: 3,
            action: "投喂".to_owned(),
        },
    ]
}

#[test]
fn compressed_batches_unpack_into_events() {
    let inner: Vec<u8> = [danmaku_message(), gift_message()].concat();
    let mut brotli = Vec::new();
    {
        let mut writer = brotli::CompressorWriter::new(&mut brotli, 4096, 5, 22);
        writer
            .write_all(&inner)
            .expect("compression writes to memory");
    }
    let mut zlib = flate2::write::ZlibEncoder::new(Vec::new(), flate2::Compression::default());
    zlib.write_all(&inner)
        .expect("compression writes to memory");
    let zlib = zlib.finish().expect("compression finishes");
    for compressed in [packet(3, 5, &brotli), packet(2, 5, &zlib)] {
        assert_eq!(decode(&compressed).expect("the batch decodes"), expected());
    }
}

#[test]
fn control_packets_are_understood() {
    let joined = packet(1, 8, br#"{"code":0}"#);
    let popularity = packet(1, 3, &42u32.to_be_bytes());
    let bytes = [joined, popularity].concat();
    assert_eq!(
        decode(&bytes).expect("the packets decode"),
        vec![LiveEvent::Joined, LiveEvent::Popularity(42)]
    );
    assert!(decode(&packet(1, 8, br#"{"code":-101}"#)).is_err());
}

#[test]
fn outgoing_packets_carry_a_sixteen_byte_header() {
    let auth = auth_packet(RoomId::new(1017), Mid::new(0), "buvid", "token");
    assert_eq!(
        u32::from_be_bytes([auth[0], auth[1], auth[2], auth[3]]) as usize,
        auth.len()
    );
    assert_eq!(
        u32::from_be_bytes([auth[8], auth[9], auth[10], auth[11]]),
        7
    );
    let body: serde_json::Value = serde_json::from_slice(&auth[16..]).expect("the body is JSON");
    assert_eq!(body["roomid"], 1017);
    assert_eq!(body["key"], "token");
    let heartbeat = heartbeat_packet();
    assert_eq!(
        u32::from_be_bytes([heartbeat[8], heartbeat[9], heartbeat[10], heartbeat[11]]),
        2
    );
}

#[test]
fn truncated_packets_are_refused() {
    let mut bytes = danmaku_message();
    bytes.truncate(bytes.len() - 3);
    assert!(decode(&bytes).is_err());
}
