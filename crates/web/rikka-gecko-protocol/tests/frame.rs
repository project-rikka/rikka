use std::io::Cursor;

use rikka_gecko_protocol::frame::{Decoder, FrameError, MAX_FRAME, encode, read_frame};
use rikka_gecko_protocol::message::Release;
use rikka_gecko_protocol::{CallbackId, EmbedderMessage};
use rikka_test_property::{Source, check};
use serde_json::{Map, Value};

const GARBAGE_MARK: u8 = 0xFF;

fn framed(json: &[u8]) -> Vec<u8> {
    let mut bytes = (json.len() as u32).to_le_bytes().to_vec();
    bytes.extend_from_slice(json);
    bytes
}

fn json(source: &mut Source, depth: usize) -> Value {
    match source.below(if depth == 0 { 4 } else { 6 }) {
        0 => Value::Null,
        1 => Value::Bool(source.bool()),
        2 => Value::from(source.int::<i64>(..)),
        3 => Value::String(source.string(0..=16)),
        4 => Value::Array(source.vec(0..=4, |source| json(source, depth - 1))),
        _ => Value::Object(
            source
                .vec(0..=4, |source| {
                    (source.string(0..=8), json(source, depth - 1))
                })
                .into_iter()
                .collect::<Map<_, _>>(),
        ),
    }
}

#[derive(Debug)]
enum Frame {
    Message(Value),
    Garbage(Vec<u8>),
}

fn frames(source: &mut Source) -> Vec<Frame> {
    source.vec(0..=8, |source| match source.chance(0.8) {
        true => Frame::Message(json(source, 3)),
        false => {
            let mut bytes = vec![GARBAGE_MARK];
            bytes.extend(source.bytes(0..=16));
            Frame::Garbage(bytes)
        }
    })
}

fn stream(frames: &[Frame]) -> Vec<u8> {
    frames
        .iter()
        .flat_map(|frame| match frame {
            Frame::Message(value) => encode(value).unwrap(),
            Frame::Garbage(bytes) => framed(bytes),
        })
        .collect()
}

fn decoded_like(frame: &Frame, decoded: Result<Option<Value>, FrameError>) {
    match (frame, decoded) {
        (Frame::Message(value), Ok(Some(decoded))) => assert_eq!(&decoded, value),
        (Frame::Garbage(_), Err(FrameError::Json(_))) => {}
        (frame, decoded) => panic!("{frame:?} decoded as {decoded:?}"),
    }
}

#[test]
fn encodes_a_little_endian_length_prefix() {
    let release = EmbedderMessage::Release(Release {
        callback: CallbackId::FIRST,
    });
    let frame = encode(&release).unwrap();
    let payload = br#"{"type":"release","callback":1}"#;
    assert_eq!(frame, framed(payload));
}

#[test]
fn frames_survive_any_chunking_and_skip_garbage_in_order() {
    check(
        |source| {
            let frames = frames(source);
            let length = stream(&frames).len();
            let mut cuts = source.vec(0..=10, |source| source.int(0..=length));
            cuts.extend([0, length]);
            cuts.sort_unstable();
            (frames, cuts)
        },
        |(frames, cuts)| {
            let bytes = stream(&frames);
            let mut decoder = Decoder::new();
            let mut expected = frames.iter();
            for window in cuts.windows(2) {
                decoder.push(&bytes[window[0]..window[1]]);
                loop {
                    let decoded = decoder.decode::<Value>();
                    if matches!(decoded, Ok(None)) {
                        break;
                    }
                    decoded_like(expected.next().expect("no more frames were sent"), decoded);
                }
            }
            assert!(expected.next().is_none(), "a frame was never decoded");
            assert_eq!(decoder.buffered(), 0);
            decoder.finish().unwrap();

            let mut reader = Cursor::new(bytes);
            for frame in &frames {
                decoded_like(frame, read_frame::<_, Value>(&mut reader));
            }
            assert!(read_frame::<_, Value>(&mut reader).unwrap().is_none());
        },
    );
}

#[test]
fn a_cut_stream_reports_exactly_the_missing_bytes() {
    check(
        |source| {
            let frames = frames(source);
            let length = stream(&frames).len();
            let cut = source.int(0..=length);
            (frames, cut)
        },
        |(frames, cut)| {
            let bytes = stream(&frames);
            let mut start = 0;
            let mut whole = 0;
            for frame in &frames {
                let end = start + framed_len(frame);
                if end > cut {
                    break;
                }
                whole += 1;
                start = end;
            }
            let partial = cut - start;
            let missing = match frames.get(whole) {
                Some(_) if partial == 0 => 0,
                Some(_) if partial < 4 => 4 - partial,
                Some(frame) => framed_len(frame) - partial,
                None => 0,
            };
            let mut decoder = Decoder::new();
            decoder.push(&bytes[..cut]);
            for frame in &frames[..whole] {
                decoded_like(frame, decoder.decode::<Value>());
            }
            assert!(matches!(decoder.decode::<Value>(), Ok(None)));
            match decoder.finish() {
                Ok(()) => assert_eq!(missing, 0),
                Err(FrameError::Truncated { missing: reported }) => assert_eq!(reported, missing),
                Err(error) => panic!("unexpected {error}"),
            }
            let mut reader = Cursor::new(&bytes[..cut]);
            for frame in &frames[..whole] {
                decoded_like(frame, read_frame::<_, Value>(&mut reader));
            }
            match read_frame::<_, Value>(&mut reader) {
                Ok(None) => assert_eq!(partial, 0),
                Err(FrameError::Truncated { missing: reported }) => assert_eq!(reported, missing),
                other => panic!("a cut frame read as {other:?}"),
            }
        },
    );
}

fn framed_len(frame: &Frame) -> usize {
    match frame {
        Frame::Message(value) => encode(value).unwrap().len(),
        Frame::Garbage(bytes) => 4 + bytes.len(),
    }
}

#[test]
fn mutated_streams_never_panic() {
    check(
        |source| {
            let frames = frames(source);
            source.mutate(&stream(&frames))
        },
        |bytes| {
            let mut decoder = Decoder::new();
            decoder.push(&bytes);
            while let Ok(Some(_)) | Err(FrameError::Json(_)) = decoder.decode::<Value>() {}
            let _ = decoder.finish();
            let mut reader = Cursor::new(bytes);
            while let Ok(Some(_)) | Err(FrameError::Json(_)) = read_frame::<_, Value>(&mut reader) {
            }
        },
    );
}

#[test]
fn rejects_frames_over_the_limit() {
    let oversized = (MAX_FRAME as u32 + 1).to_le_bytes();

    let mut reader = Cursor::new(oversized.to_vec());
    let error = read_frame::<_, Value>(&mut reader).unwrap_err();
    assert!(matches!(error, FrameError::TooLarge { length } if length == MAX_FRAME + 1));

    let mut decoder = Decoder::new();
    decoder.push(&oversized);
    let error = decoder.decode::<Value>().unwrap_err();
    assert!(matches!(error, FrameError::TooLarge { .. }));

    let huge = Value::String("x".repeat(MAX_FRAME));
    assert!(
        matches!(encode(&huge), Err(FrameError::TooLarge { length }) if length == MAX_FRAME + 2)
    );
}

#[test]
fn replaces_unpaired_surrogate_escapes_from_javascript_json() {
    let cases: [(&[u8], &str); 5] = [
        (br#""\ud83d\ude00""#, "\u{1F600}"),
        (br#""a\ud83db""#, "a\u{FFFD}b"),
        (br#""\ude00\ud83d""#, "\u{FFFD}\u{FFFD}"),
        (br#""\\ud83d""#, "\\ud83d"),
        (br#""\ud83d\n""#, "\u{FFFD}\n"),
    ];
    for (json, expected) in cases {
        let mut decoder = Decoder::new();
        decoder.push(&framed(json));
        assert_eq!(
            decoder.decode::<String>().unwrap().as_deref(),
            Some(expected)
        );
        let mut reader = Cursor::new(framed(json));
        assert_eq!(
            read_frame::<_, String>(&mut reader).unwrap().as_deref(),
            Some(expected)
        );
    }
}
