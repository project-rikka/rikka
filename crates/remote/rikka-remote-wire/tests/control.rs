use rikka_remote_wire::{
    Chroma, Chromas, ClientMessage, ClipboardContent, ClipboardEntry, ClipboardMessage, Codec,
    CursorShape, DecodeError, Decoder, Depths, Display, EndReason, HEADER_BYTES, Header,
    LONGEST_MESSAGE, PointerMode, Refusal, ServerMessage, SignIn, Stats, Stream, Viewport,
};
use rikka_test_property::{Source, check};

fn text(source: &mut Source) -> String {
    source.string(0..=24)
}

fn bytes(source: &mut Source) -> Vec<u8> {
    source.bytes(0..=64)
}

fn viewport(source: &mut Source) -> Viewport {
    Viewport {
        width: source.int(..),
        height: source.int(..),
        refresh_mhz: source.int(..),
    }
}

fn decoder(source: &mut Source) -> Decoder {
    Decoder {
        codec: source.pick(Codec::ALL),
        chromas: Chromas::from_bits(source.int(..)),
        depths: Depths::from_bits(source.int(..)),
        max_width: source.int(..),
        max_height: source.int(..),
    }
}

fn clipboard_entry(source: &mut Source) -> ClipboardEntry {
    ClipboardEntry {
        mime: text(source),
        content: match source.bool() {
            true => ClipboardContent::Inline(bytes(source)),
            false => ClipboardContent::Deferred,
        },
    }
}

fn clipboard(source: &mut Source) -> ClipboardMessage {
    match source.below(3) {
        0 => ClipboardMessage::Offer {
            serial: source.int(..),
            entries: source.vec(0..=4, clipboard_entry),
        },
        1 => ClipboardMessage::Request {
            serial: source.int(..),
            request: source.int(..),
            mime: text(source),
        },
        _ => ClipboardMessage::Unavailable {
            request: source.int(..),
        },
    }
}

fn client_message(source: &mut Source) -> ClientMessage {
    match source.below(9) {
        0 => ClientMessage::Hello {
            version: source.int(..),
            device: text(source),
            platform: text(source),
        },
        1 => ClientMessage::SignIn(SignIn::Password {
            password: text(source),
            remember: source.bool(),
        }),
        2 => ClientMessage::SignIn(SignIn::Token(bytes(source))),
        3 => ClientMessage::Start {
            viewport: viewport(source),
            decoders: source.vec(0..=6, decoder),
            sound: source.bool(),
        },
        4 => ClientMessage::Viewport(viewport(source)),
        5 => ClientMessage::PointerLock(source.bool()),
        6 => ClientMessage::Clipboard(clipboard(source)),
        7 => ClientMessage::Ping(source.int(..)),
        _ => source.pick(&[ClientMessage::Keyframe, ClientMessage::SignOut]),
    }
}

fn server_message(source: &mut Source) -> ServerMessage {
    match source.below(14) {
        0 => ServerMessage::Welcome {
            version: source.int(..),
            host: text(source),
            user: text(source),
        },
        1 => ServerMessage::SignedIn {
            token: bytes(source),
        },
        2 => ServerMessage::Refused {
            reason: source.pick(Refusal::ALL),
            retry_after_ms: source.int(..),
            detail: text(source),
        },
        3 => ServerMessage::Display(Display {
            name: text(source),
            width: source.int(..),
            height: source.int(..),
            refresh_mhz: source.int(..),
        }),
        4 => ServerMessage::Stream(Stream {
            stream: source.int(..),
            codec: source.pick(Codec::ALL),
            chroma: source.pick(Chroma::ALL),
            depth: source.int(..),
            width: source.int(..),
            height: source.int(..),
            frame_rate_mhz: source.int(..),
            encoder: text(source),
        }),
        5 => {
            let (width, height) = (source.int(0..=6u16), source.int(0..=6u16));
            let area = usize::from(width) * usize::from(height) * 4;
            ServerMessage::CursorShape(CursorShape {
                serial: source.int(..),
                width,
                height,
                hotspot_x: source.int(..),
                hotspot_y: source.int(..),
                rgba: source.bytes(area..=area),
            })
        }
        6 => ServerMessage::Cursor(source.int(..)),
        7 => ServerMessage::Clipboard(clipboard(source)),
        8 => ServerMessage::Stats(Stats {
            target_bps: source.int(..),
            estimate_bps: source.int(..),
            frame_rate_mhz: source.int(..),
            encode_us: source.int(..),
            protection_permille: source.int(..),
            loss_permille: source.int(..),
            rtt_us: source.int(..),
        }),
        9 => ServerMessage::Pong(source.int(..)),
        10 => ServerMessage::Ended(source.pick(EndReason::ALL)),
        11 => ServerMessage::FileSaved {
            id: source.int(..),
            name: text(source),
        },
        12 => ServerMessage::FileFailed {
            id: source.int(..),
            reason: text(source),
        },
        _ => ServerMessage::PointerMode(source.pick(PointerMode::ALL)),
    }
}

fn split(framed: &[u8]) -> (Header, &[u8]) {
    let header = Header::parse(framed[..HEADER_BYTES].try_into().unwrap()).unwrap();
    let body = &framed[HEADER_BYTES..];
    assert_eq!(header.body, body.len());
    (header, body)
}

fn decodes_only_whole<T: std::fmt::Debug + PartialEq>(
    message: &T,
    framed: &[u8],
    decode: impl Fn(u8, &[u8]) -> Result<T, DecodeError>,
) {
    let (header, body) = split(framed);
    assert_eq!(decode(header.kind, body).as_ref(), Ok(message));
    for end in 0..body.len() {
        assert!(decode(header.kind, &body[..end]).is_err(), "prefix {end}");
    }
    let mut longer = body.to_vec();
    longer.push(0);
    assert!(decode(header.kind, &longer).is_err(), "a trailing byte");
}

#[test]
fn client_messages_round_trip_and_reject_cut_or_padded_bodies() {
    check(client_message, |message| {
        decodes_only_whole(&message, &message.encode(), ClientMessage::decode);
    });
}

#[test]
fn server_messages_round_trip_and_reject_cut_or_padded_bodies() {
    check(server_message, |message| {
        decodes_only_whole(&message, &message.encode(), ServerMessage::decode);
    });
}

#[test]
fn headers_accept_exactly_lengths_from_one_to_the_longest() {
    check(
        |source| (source.int::<u32>(..), source.int::<u8>(..)),
        |(length, kind)| {
            let [a, b, c, d] = length.to_le_bytes();
            let parsed = Header::parse([a, b, c, d, kind]);
            match length {
                0 => assert_eq!(parsed, Err(DecodeError::Empty)),
                1..=LONGEST_MESSAGE => assert_eq!(
                    parsed,
                    Ok(Header {
                        kind,
                        body: length as usize - 1
                    })
                ),
                _ => assert_eq!(parsed, Err(DecodeError::TooLong(u64::from(length)))),
            }
        },
    );
}

#[test]
fn mutated_bodies_never_panic() {
    check(
        |source| {
            let (kind, body) = match source.bool() {
                true => {
                    let framed = client_message(source).encode();
                    (framed[4], framed[HEADER_BYTES..].to_vec())
                }
                false => {
                    let framed = server_message(source).encode();
                    (framed[4], framed[HEADER_BYTES..].to_vec())
                }
            };
            let kind = match source.below(3) {
                0 => kind,
                1 => kind ^ 0x80,
                _ => source.int(..),
            };
            (kind, source.mutate(&body))
        },
        |(kind, body)| {
            let _ = ClientMessage::decode(kind, &body);
            let _ = ServerMessage::decode(kind, &body);
        },
    );
}
