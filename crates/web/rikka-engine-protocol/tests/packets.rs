use std::os::fd::OwnedFd;

use rikka_engine_protocol::messages::{
    FromEngine, SelectionData, TabState, ToEngine, from_engine, to_engine,
};
use rikka_engine_protocol::{Inbox, MAX_BODY, Packet, Queue, Receipt, memory, pair};
use rustix::net::{SendFlags, send};

fn received(inbox: &mut Inbox, socket: &OwnedFd) -> Packet<ToEngine> {
    match inbox.receive(socket).expect("receive a packet") {
        Receipt::Packet(packet) => packet,
        other => panic!("no packet but {other:?}"),
    }
}

#[test]
fn long_messages_and_descriptors_arrive_whole() {
    let (ours, theirs) = pair().expect("socket pair");
    let (mut inbox, mut queue) = (Inbox::default(), Queue::default());
    let long = "六花".repeat(MAX_BODY);
    let selection = ToEngine {
        message: Some(to_engine::Message::SelectionData(SelectionData {
            request: 7,
            fd: Some(0),
        })),
    };
    let devtools = ToEngine {
        message: Some(to_engine::Message::Devtools(
            rikka_engine_protocol::messages::Devtools {
                message: long.clone(),
            },
        )),
    };
    let file = memory::write(b"copied").expect("memory file");
    queue
        .push(Packet::new(selection.clone()).with_descriptors([file]))
        .expect("queue a selection");
    queue
        .push(Packet::new(devtools.clone()))
        .expect("queue a long message");
    queue.flush(&ours).expect("send");
    assert!(queue.is_empty());

    let mut first = received(&mut inbox, &theirs);
    assert_eq!(first.message, selection);
    let file = first.take(0).expect("descriptor");
    assert_eq!(memory::read(file).expect("contents"), b"copied");
    assert!(first.take(0).is_none());
    assert_eq!(received(&mut inbox, &theirs).message, devtools);
    assert!(matches!(
        inbox.receive::<ToEngine>(&theirs),
        Ok(Receipt::Drained)
    ));

    drop(ours);
    assert!(matches!(
        inbox.receive::<ToEngine>(&theirs),
        Ok(Receipt::Closed)
    ));
}

#[test]
fn malformed_packets_are_refused() {
    let (ours, theirs) = pair().expect("socket pair");
    let mut inbox = Inbox::default();
    for packet in [&[2_u8, 0][..], &[1], &[0, 0xff]] {
        send(&ours, packet, SendFlags::empty()).expect("send");
        assert!(
            inbox.receive::<FromEngine>(&theirs).is_err(),
            "{packet:?} was taken"
        );
    }
}

#[test]
fn unknown_messages_leave_no_content() {
    let (ours, theirs) = pair().expect("socket pair");
    let mut inbox = Inbox::default();
    let later = [0_u8, 0xfa, 0xff, 0x7f, 0x00];
    send(&ours, &later, SendFlags::empty()).expect("send");
    let Receipt::Packet(packet) = inbox.receive::<FromEngine>(&theirs).expect("receive") else {
        panic!("no packet");
    };
    assert!(packet.message.message.is_none());
    let state = from_engine::Message::TabChanged(rikka_engine_protocol::messages::TabChanged {
        state: Some(TabState::default()),
        ..Default::default()
    });
    assert!(
        matches!(state, from_engine::Message::TabChanged(changed) if changed.security.is_none())
    );
}
