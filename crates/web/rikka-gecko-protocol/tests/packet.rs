use std::os::fd::OwnedFd;

use rikka_gecko_protocol::display::{
    Button, DragActions, DragIcon, EmbedderMessage, GeckoMessage, Image, Modifiers, SelectionKind,
    Span,
};
use rikka_gecko_protocol::packet::{Message, PacketError};
use rikka_test_property::{Source, check};

fn memfd() -> OwnedFd {
    rustix::fs::memfd_create("packet", rustix::fs::MemfdFlags::CLOEXEC).expect("a memfd")
}

fn bytes_of(message: &EmbedderMessage) -> Vec<u8> {
    message.encode().expect("message encodes").bytes().to_vec()
}

#[test]
fn layout_matches_engine_wire() {
    let cases: Vec<(EmbedderMessage, Vec<u8>)> = vec![
        (
            EmbedderMessage::Geometry {
                view: 7,
                width: 1280,
                height: 720,
                scale: 1.5,
            },
            [
                &[1, 0, 0, 0][..],
                &7u32.to_le_bytes(),
                &1280u32.to_le_bytes(),
                &720u32.to_le_bytes(),
                &1.5f64.to_le_bytes(),
            ]
            .concat(),
        ),
        (
            EmbedderMessage::PointerButton {
                view: 2,
                x: 10.5,
                y: -3.0,
                button: Button::Secondary,
                pressed: true,
                modifiers: Modifiers::SHIFT | Modifiers::ALT,
            },
            [
                &[8, 0, 0, 0][..],
                &2u32.to_le_bytes(),
                &10.5f32.to_le_bytes(),
                &(-3.0f32).to_le_bytes(),
                &[2, 1, 5],
            ]
            .concat(),
        ),
        (
            EmbedderMessage::Preedit {
                view: 1,
                text: "かな".into(),
                cursor: Some(Span { start: 3, end: 6 }),
            },
            [
                &[14, 0, 0, 0][..],
                &1u32.to_le_bytes(),
                &6u32.to_le_bytes(),
                "かな".as_bytes(),
                &[1],
                &3u32.to_le_bytes(),
                &6u32.to_le_bytes(),
            ]
            .concat(),
        ),
        (
            EmbedderMessage::Selection {
                kind: SelectionKind::Primary,
                mimes: vec!["text/plain".into()],
            },
            [
                &[16, 0, 0, 0][..],
                &[1],
                &1u32.to_le_bytes(),
                &10u32.to_le_bytes(),
                b"text/plain",
            ]
            .concat(),
        ),
    ];
    for (message, expected) in cases {
        assert_eq!(bytes_of(&message), expected, "{message:?}");
    }
}

#[test]
fn fds_travel_beside_fields() {
    let fd = memfd();
    let message = EmbedderMessage::SelectionSend {
        kind: SelectionKind::Clipboard,
        serial: 9,
        mime: "text/html".into(),
        fd,
    };
    let packet = message.encode().expect("message encodes");
    assert_eq!(packet.bytes()[2..4], [1, 0]);
    assert_eq!(packet.fds().len(), 1);
    let bytes = packet.bytes().to_vec();
    let decoded = EmbedderMessage::decode(&bytes, vec![memfd()]).expect("message decodes");
    assert!(matches!(
        decoded,
        EmbedderMessage::SelectionSend { kind: SelectionKind::Clipboard, serial: 9, ref mime, .. }
            if mime == "text/html"
    ));
}

#[test]
fn drag_icon_travels_with_drag_start() {
    let image = Image {
        width: 32,
        height: 16,
        hotspot_x: 4,
        hotspot_y: -1,
    };
    let message = GeckoMessage::DragStart {
        view: 4,
        serial: 12,
        mimes: vec!["text/plain".into()],
        actions: DragActions::COPY,
        icon: Some(DragIcon {
            image,
            pixels: memfd(),
        }),
    };
    let packet = message.encode().expect("message encodes");
    assert_eq!(packet.fds().len(), 1);
    let bytes = packet.bytes().to_vec();
    match GeckoMessage::decode(&bytes, vec![memfd()]).expect("message decodes") {
        GeckoMessage::DragStart {
            serial: 12,
            icon: Some(icon),
            ..
        } => assert_eq!(icon.image, image),
        other => panic!("decoded {other:?}"),
    }
}

#[test]
fn malformed_packets_are_refused() {
    let focus = bytes_of(&EmbedderMessage::Focus {
        view: 1,
        focused: true,
    });
    let mut trailing = focus.clone();
    trailing.push(0);
    let mut bad_bool = focus.clone();
    *bad_bool.last_mut().expect("focus has a body") = 2;
    let cases: Vec<(Vec<u8>, Vec<OwnedFd>, PacketError)> = vec![
        (vec![1, 0], Vec::new(), PacketError::Short),
        (vec![99, 0, 0, 0], Vec::new(), PacketError::Opcode(99)),
        (
            focus[..focus.len() - 1].to_vec(),
            Vec::new(),
            PacketError::Truncated,
        ),
        (trailing, Vec::new(), PacketError::Trailing(1)),
        (
            focus.clone(),
            vec![memfd()],
            PacketError::FdCount {
                announced: 0,
                received: 1,
            },
        ),
        (
            bad_bool,
            Vec::new(),
            PacketError::Invalid {
                field: "bool",
                value: 2,
            },
        ),
        (
            [&[6, 0, 0, 0][..], &1u32.to_le_bytes(), &[0; 8], &[0x80]].concat(),
            Vec::new(),
            PacketError::Invalid {
                field: "Modifiers",
                value: 0x80,
            },
        ),
    ];
    for (bytes, fds, expected) in cases {
        let error = EmbedderMessage::decode(&bytes, fds).expect_err("packet is refused");
        assert_eq!(error, expected);
    }
}

fn packet(source: &mut Source) -> (Vec<u8>, usize) {
    let fds = source.int(0..=2usize);
    let announced = match source.chance(0.9) {
        true => fds as u16,
        false => source.int(..),
    };
    let mut bytes = source.int::<u16>(0..=25).to_le_bytes().to_vec();
    bytes.extend_from_slice(&announced.to_le_bytes());
    bytes.extend(source.bytes(0..=48));
    (bytes, fds)
}

fn accepted_is_canonical<M: Message + std::fmt::Debug>(bytes: &[u8], fds: usize) {
    let Ok(message) = M::decode(bytes, (0..fds).map(|_| memfd()).collect()) else {
        return;
    };
    let packet = message.encode().expect("a decoded message encodes");
    assert_eq!(packet.bytes(), bytes, "{message:?}");
    assert_eq!(packet.fds().len(), fds);
}

#[test]
fn every_accepted_packet_encodes_back_to_the_same_bytes() {
    check(packet, |(bytes, fds)| {
        accepted_is_canonical::<EmbedderMessage>(&bytes, fds);
        accepted_is_canonical::<GeckoMessage>(&bytes, fds);
    });
}
