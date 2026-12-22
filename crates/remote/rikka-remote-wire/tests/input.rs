use rikka_remote_wire::{
    Button, ClientDatagram, ClipboardHeader, DecodeError, FileHeader, Input, InputEvent, Parsed,
    PlacedEvent, Pointing, Position, Travel,
};
use rikka_test_property::{Source, check};

fn pointer(source: &mut Source) -> Option<Pointing> {
    match source.below(3) {
        0 => None,
        1 => Some(Pointing::At(Position {
            x: source.int(..),
            y: source.int(..),
        })),
        _ => Some(Pointing::Travelled(Travel {
            x: source.int(..),
            y: source.int(..),
        })),
    }
}

fn event(source: &mut Source) -> InputEvent {
    let float = |source: &mut Source| match source.chance(0.9) {
        true => source.float(-1.0e6..=1.0e6),
        false => source.any_float(),
    };
    match source.below(5) {
        0 => InputEvent::Key {
            code: source.int(..),
            pressed: source.bool(),
        },
        1 => InputEvent::Button {
            button: source.pick(Button::ALL),
            pressed: source.bool(),
        },
        2 => InputEvent::Wheel {
            dx: source.int(..),
            dy: source.int(..),
        },
        3 => InputEvent::Scroll {
            dx: float(source),
            dy: float(source),
        },
        _ => InputEvent::ReleaseAll,
    }
}

pub(crate) fn input(source: &mut Source) -> Input {
    Input {
        seq: source.int(..),
        pointer: pointer(source),
        first: source.int(..),
        events: source.vec(0..=12, |source| PlacedEvent {
            pointer: pointer(source),
            event: event(source),
        }),
    }
}

fn is_finite(input: &Input) -> bool {
    input.events.iter().all(|placed| match placed.event {
        InputEvent::Scroll { dx, dy } => dx.is_finite() && dy.is_finite(),
        _ => true,
    })
}

#[test]
fn input_round_trips_only_whole_and_only_with_finite_distances() {
    check(input, |input| {
        let finite = is_finite(&input);
        let datagram = ClientDatagram::Input(input);
        let mut bytes = Vec::new();
        datagram.encode(&mut bytes);
        match finite {
            true => assert_eq!(ClientDatagram::decode(&bytes), Ok(datagram)),
            false => assert!(matches!(
                ClientDatagram::decode(&bytes),
                Err(DecodeError::NonFinite(_))
            )),
        }
        for end in 0..bytes.len() {
            assert!(
                ClientDatagram::decode(&bytes[..end]).is_err(),
                "prefix {end}"
            );
        }
    });
}

#[test]
fn travel_is_measured_across_the_wrap_of_its_total() {
    let before = Travel {
        x: i32::MAX - 127,
        y: 0,
    };
    let after = Travel {
        x: i32::MIN + 128,
        y: -512,
    };
    assert_eq!(after.since(before), (1.0, -2.0));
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
fn mutated_file_headers_never_panic_or_overread() {
    check(
        |source| {
            let mut bytes = Vec::new();
            FileHeader {
                id: source.int(..),
                name: source.string(0..=24),
                size: source.int(..),
            }
            .encode(&mut bytes);
            source.mutate(&bytes)
        },
        |bytes| {
            if let Ok(Parsed::Complete { consumed, .. }) = FileHeader::parse(&bytes) {
                assert!(consumed <= bytes.len());
            }
        },
    );
}
