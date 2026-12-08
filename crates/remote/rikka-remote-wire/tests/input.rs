use rikka_remote_wire::{
    Button, ClipboardHeader, DecodeError, FileHeader, InputEvent, Parsed, Position,
};
use rikka_test_property::{Source, check};

fn event(source: &mut Source) -> InputEvent {
    let float = |source: &mut Source| match source.chance(0.9) {
        true => source.float(-1.0e6..=1.0e6),
        false => source.any_float(),
    };
    match source.below(7) {
        0 => InputEvent::Key {
            code: source.int(..),
            pressed: source.bool(),
        },
        1 => InputEvent::Button {
            button: source.pick(Button::ALL),
            pressed: source.bool(),
            at: Position {
                x: source.int(..),
                y: source.int(..),
            },
        },
        2 => InputEvent::Wheel {
            dx: source.int(..),
            dy: source.int(..),
        },
        3 => InputEvent::Scroll {
            dx: float(source),
            dy: float(source),
        },
        4 => InputEvent::Relative {
            dx: float(source),
            dy: float(source),
        },
        5 => InputEvent::Text(source.string(0..=24)),
        _ => InputEvent::ReleaseAll,
    }
}

fn is_finite(event: &InputEvent) -> bool {
    match event {
        InputEvent::Scroll { dx, dy } | InputEvent::Relative { dx, dy } => {
            dx.is_finite() && dy.is_finite()
        }
        _ => true,
    }
}

#[test]
fn input_events_parse_back_from_any_prefix_of_a_stream() {
    check(
        |source| source.vec(0..=12, event),
        |events| {
            let mut stream = Vec::new();
            let mut ends = Vec::new();
            for event in &events {
                event.encode(&mut stream);
                ends.push(stream.len());
            }
            let mut start = 0;
            for (event, end) in events.iter().zip(ends) {
                for cut in start..end {
                    let parsed = InputEvent::parse(&stream[start..cut]);
                    assert!(
                        parsed == Ok(Parsed::Incomplete)
                            || (!is_finite(event)
                                && matches!(parsed, Err(DecodeError::NonFinite(_)))),
                        "{event:?} cut at {cut} parsed as {parsed:?}"
                    );
                }
                let parsed = InputEvent::parse(&stream[start..]);
                match is_finite(event) {
                    true => assert_eq!(
                        parsed,
                        Ok(Parsed::Complete {
                            value: event.clone(),
                            consumed: end - start
                        })
                    ),
                    false => {
                        assert!(matches!(parsed, Err(DecodeError::NonFinite(_))));
                        return;
                    }
                }
                start = end;
            }
        },
    );
}

#[test]
fn file_headers_parse_only_once_whole() {
    check(
        |source| {
            let header = FileHeader {
                id: source.int(..),
                name: source.string(0..=24),
                size: source.int(..),
            };
            (header, source.bytes(0..=8))
        },
        |(header, contents)| {
            let mut bytes = Vec::new();
            header.encode(&mut bytes);
            let length = bytes.len();
            bytes.extend_from_slice(&contents);
            for cut in 0..length {
                assert_eq!(FileHeader::parse(&bytes[..cut]), Ok(Parsed::Incomplete));
            }
            assert_eq!(
                FileHeader::parse(&bytes),
                Ok(Parsed::Complete {
                    value: header,
                    consumed: length
                })
            );
        },
    );
}

#[test]
fn clipboard_headers_round_trip_in_their_fixed_size() {
    check(
        |source| ClipboardHeader {
            request: source.int(..),
            size: source.int(..),
        },
        |header| {
            let mut bytes = Vec::new();
            header.encode(&mut bytes);
            let bytes: [u8; ClipboardHeader::BYTES] = bytes.try_into().unwrap();
            assert_eq!(ClipboardHeader::decode(bytes), header);
        },
    );
}

#[test]
fn mutated_input_never_panics_or_overreads() {
    check(
        |source| {
            let mut bytes = Vec::new();
            for event in source.vec(1..=4, event) {
                event.encode(&mut bytes);
            }
            source.mutate(&bytes)
        },
        |bytes| {
            if let Ok(Parsed::Complete { consumed, .. }) = InputEvent::parse(&bytes) {
                assert!(consumed <= bytes.len());
            }
            if let Ok(Parsed::Complete { consumed, .. }) = FileHeader::parse(&bytes) {
                assert!(consumed <= bytes.len());
            }
        },
    );
}
