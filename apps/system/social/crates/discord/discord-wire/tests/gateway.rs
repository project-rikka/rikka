use discord_wire::{Closing, Frame, Hello, InflateError, Inflater, ReadySession};
use flate2::{Compress, Compression, FlushCompress};

#[test]
fn close_codes_choose_how_to_reconnect() {
    let cases = [
        (None, Closing::Resume),
        (Some(1006), Closing::Resume),
        (Some(4000), Closing::Resume),
        (Some(1000), Closing::Restart),
        (Some(1001), Closing::Restart),
        (Some(4007), Closing::Restart),
        (Some(4009), Closing::Restart),
        (Some(4004), Closing::SignedOut),
        (Some(4010), Closing::SignedOut),
        (Some(4014), Closing::SignedOut),
    ];
    for (code, expected) in cases {
        assert_eq!(Closing::from_code(code), expected, "{code:?}");
    }
}

#[test]
fn frames_keep_dispatch_data_raw() {
    let text = r#"{"op":0,"s":12,"t":"MESSAGE_CREATE","d":{"id":"1","content":"hi"}}"#;
    let frame: Frame<'_> = serde_json::from_str(text).unwrap();
    assert_eq!(frame.op, 0);
    assert_eq!(frame.s, Some(12));
    assert_eq!(frame.t, Some("MESSAGE_CREATE"));
    assert_eq!(frame.d.unwrap().get(), r#"{"id":"1","content":"hi"}"#);
    let hello: Frame<'_> =
        serde_json::from_str(r#"{"op":10,"s":null,"t":null,"d":{"heartbeat_interval":41250}}"#)
            .unwrap();
    let interval: Hello = serde_json::from_str(hello.d.unwrap().get()).unwrap();
    assert_eq!(interval.heartbeat_interval, 41250);
}

fn compressed(stream: &mut Compress, payload: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(payload.len() / 500 + 1024);
    stream
        .compress_vec(payload, &mut out, FlushCompress::Sync)
        .unwrap();
    out
}

#[test]
fn payloads_inflate_across_messages() {
    let mut stream = Compress::new(Compression::default(), true);
    let mut inflater = Inflater::new();
    for payload in [r#"{"op":10}"#, r#"{"op":11}"#] {
        let sent = compressed(&mut stream, payload.as_bytes());
        let (first, second) = sent.split_at(3);
        assert_eq!(inflater.push(first).unwrap(), None);
        assert_eq!(
            inflater.push(second).unwrap().as_deref(),
            Some(payload.as_bytes())
        );
    }
}

#[test]
fn a_decompression_bomb_is_refused() {
    let zeros = vec![0; 300 << 20];
    let mut stream = Compress::new(Compression::fast(), true);
    let mut bomb = Vec::with_capacity(4 << 20);
    stream
        .compress_vec(&zeros, &mut bomb, FlushCompress::Sync)
        .unwrap();
    assert_eq!(stream.total_in(), zeros.len() as u64);
    drop(zeros);
    assert!(matches!(
        Inflater::new().push(&bomb),
        Err(InflateError::TooLarge)
    ));
}

#[test]
fn sessions_resume_only_at_discord() {
    let cases = [
        ("wss://gateway-us-east1-b.discord.gg", true),
        ("wss://gateway-us-east1-b.discord.gg/", true),
        ("ws://gateway.discord.gg", false),
        ("wss://discord.gg.evil.example", false),
        ("wss://evil.example/.discord.gg", false),
        ("wss://evil.example?.discord.gg", false),
        ("wss://token@evil.example#.discord.gg", false),
    ];
    for (address, kept) in cases {
        let ready: ReadySession = serde_json::from_value(serde_json::json!({
            "session_id": "s",
            "resume_gateway_url": address,
        }))
        .unwrap();
        assert_eq!(ready.resume_url().is_some(), kept, "{address}");
    }
}
