use std::io::IoSlice;
use std::mem::MaybeUninit;
use std::os::fd::{AsFd, OwnedFd};
use std::os::unix::net::UnixStream;

use rikka_test_property::{Source, check};
use rikka_wayland_wire::{
    ArgType, Connection, Fill, Flush, INCOMING_INITIAL, MAX_FDS_PER_MESSAGE, MAX_MESSAGE_SIZE,
    NewId, Signature, WireError,
};
use rustix::net::{
    RecvAncillaryBuffer, RecvAncillaryMessage, RecvFlags, SendAncillaryBuffer,
    SendAncillaryMessage, SendFlags, recvmsg, sendmsg,
};

use crate::{marker, memfd};

const MESSAGES: std::ops::RangeInclusive<usize> = 0..=12;
const VALUES: std::ops::RangeInclusive<usize> = 0..=10;
const OVERSIZED: std::ops::RangeInclusive<usize> = MAX_MESSAGE_SIZE - 7..=MAX_MESSAGE_SIZE + 64;

#[derive(Clone, Debug)]
enum Value {
    Int(i32),
    Uint(u32),
    Fixed(f64),
    String(String),
    NullableString(Option<String>),
    Object(u32),
    NullableObject(Option<u32>),
    NewId(u32),
    UntypedNewId {
        interface: String,
        version: u32,
        id: u32,
    },
    Array(Vec<u8>),
    Fd(u8),
}

#[derive(Debug)]
struct Sent {
    object: u32,
    opcode: u16,
    values: Vec<Value>,
}

fn value(source: &mut Source, fds: &mut usize) -> Value {
    match source.below(12) {
        0 => Value::Int(source.int(..)),
        1 => Value::Uint(source.int(..)),
        2 => Value::Fixed(match source.bool() {
            true => f64::from(source.int::<i32>(..)) / 256.0,
            false => source.any_float(),
        }),
        3 => Value::String(source.string(0..=24)),
        4 => Value::NullableString(source.bool().then(|| source.string(0..=24))),
        5 => Value::Object(source.int(1..)),
        6 => Value::NullableObject(source.bool().then(|| source.int(1..))),
        7 => Value::NewId(source.int(1..)),
        8 => Value::UntypedNewId {
            interface: source.string(0..=16),
            version: source.int(..),
            id: source.int(1..),
        },
        9 if source.chance(0.05) => Value::Array(source.bytes(OVERSIZED)),
        10 if *fds < MAX_FDS_PER_MESSAGE => {
            *fds += 1;
            Value::Fd(source.int(..))
        }
        _ => Value::Array(source.bytes(0..=200)),
    }
}

fn messages(source: &mut Source) -> Vec<Sent> {
    let mut fds = 0;
    source.vec(MESSAGES, |source| Sent {
        object: source.int(..),
        opcode: source.int(..),
        values: source.vec(VALUES, |source| value(source, &mut fds)),
    })
}

fn fixed(value: f64) -> i32 {
    (value * 256.0).round() as i32
}

fn truncated(text: &str) -> &str {
    text.split('\0').next().unwrap_or_default()
}

fn push_word(out: &mut Vec<u8>, word: u32) {
    out.extend_from_slice(&word.to_ne_bytes());
}

fn push_bytes(out: &mut Vec<u8>, bytes: &[u8]) {
    push_word(out, bytes.len() as u32);
    out.extend_from_slice(bytes);
    out.resize(out.len().next_multiple_of(4), 0);
}

fn push_text(out: &mut Vec<u8>, text: Option<&str>) {
    match text {
        Some(text) => {
            let mut bytes = truncated(text).as_bytes().to_vec();
            bytes.push(0);
            push_bytes(out, &bytes);
        }
        None => push_word(out, 0),
    }
}

fn encoded(message: &Sent) -> Vec<u8> {
    let mut body = Vec::new();
    for value in &message.values {
        match value {
            Value::Int(value) => push_word(&mut body, *value as u32),
            Value::Uint(value) | Value::Object(value) | Value::NewId(value) => {
                push_word(&mut body, *value);
            }
            Value::Fixed(value) => push_word(&mut body, fixed(*value) as u32),
            Value::String(text) => push_text(&mut body, Some(text)),
            Value::NullableString(text) => push_text(&mut body, text.as_deref()),
            Value::NullableObject(id) => push_word(&mut body, id.unwrap_or(0)),
            Value::UntypedNewId {
                interface,
                version,
                id,
            } => {
                push_text(&mut body, Some(interface));
                push_word(&mut body, *version);
                push_word(&mut body, *id);
            }
            Value::Array(bytes) => push_bytes(&mut body, bytes),
            Value::Fd(_) => {}
        }
    }
    let size = (8 + body.len()) as u32;
    let mut bytes = Vec::with_capacity(8 + body.len());
    push_word(&mut bytes, message.object);
    push_word(&mut bytes, (size << 16) | u32::from(message.opcode));
    bytes.extend_from_slice(&body);
    bytes
}

fn write(connection: &Connection, message: &Sent) -> Result<(), WireError> {
    let mut writer = connection.write(message.object, message.opcode);
    for value in &message.values {
        match value {
            Value::Int(value) => writer.int(*value),
            Value::Uint(value) => writer.uint(*value),
            Value::Fixed(value) => writer.fixed(*value),
            Value::String(text) => writer.string(text),
            Value::NullableString(text) => writer.nullable_string(text.as_deref()),
            Value::Object(id) | Value::NewId(id) => writer.object_id(*id),
            Value::NullableObject(id) => writer.object_id(id.unwrap_or(0)),
            Value::UntypedNewId {
                interface,
                version,
                id,
            } => writer.string(interface).uint(*version).uint(*id),
            Value::Array(bytes) => writer.array(bytes),
            Value::Fd(marker) => writer.fd(memfd(*marker)),
        };
    }
    writer.finish()
}

fn signature(message: &Sent) -> Signature {
    let kinds: Vec<ArgType> = message
        .values
        .iter()
        .map(|value| match value {
            Value::Int(_) => ArgType::Int,
            Value::Uint(_) => ArgType::Uint,
            Value::Fixed(_) => ArgType::Fixed,
            Value::String(_) => ArgType::String,
            Value::NullableString(_) => ArgType::NullableString,
            Value::Object(_) => ArgType::Object,
            Value::NullableObject(_) => ArgType::NullableObject,
            Value::NewId(_) => ArgType::NewId,
            Value::UntypedNewId { .. } => ArgType::UntypedNewId,
            Value::Array(_) => ArgType::Array,
            Value::Fd(_) => ArgType::Fd,
        })
        .collect();
    Box::leak(kinds.into_boxed_slice())
}

fn markers(message: &Sent) -> impl Iterator<Item = u8> + '_ {
    message.values.iter().filter_map(|value| match value {
        Value::Fd(marker) => Some(*marker),
        _ => None,
    })
}

fn receive_all(stream: &UnixStream) -> (Vec<u8>, Vec<OwnedFd>) {
    let (mut bytes, mut fds) = (Vec::new(), Vec::new());
    let mut chunk = [0u8; 4096];
    loop {
        let mut space =
            [MaybeUninit::<u8>::uninit(); rustix::cmsg_space!(ScmRights(MAX_FDS_PER_MESSAGE))];
        let mut control = RecvAncillaryBuffer::new(&mut space);
        let received = match recvmsg(
            stream,
            &mut [std::io::IoSliceMut::new(&mut chunk)],
            &mut control,
            RecvFlags::DONTWAIT | RecvFlags::CMSG_CLOEXEC,
        ) {
            Ok(received) => received,
            Err(rustix::io::Errno::AGAIN) => return (bytes, fds),
            Err(error) => panic!("failed to read the encoded stream: {error}"),
        };
        for message in control.drain() {
            if let RecvAncillaryMessage::ScmRights(arrived) = message {
                fds.extend(arrived);
            }
        }
        bytes.extend_from_slice(&chunk[..received.bytes]);
    }
}

fn send(stream: &UnixStream, bytes: &[u8], fds: &[OwnedFd]) {
    let borrowed: Vec<_> = fds.iter().map(AsFd::as_fd).collect();
    let mut space =
        [MaybeUninit::<u8>::uninit(); rustix::cmsg_space!(ScmRights(MAX_FDS_PER_MESSAGE))];
    let mut control = SendAncillaryBuffer::new(&mut space);
    if !borrowed.is_empty() {
        assert!(control.push(SendAncillaryMessage::ScmRights(&borrowed)));
    }
    let sent = sendmsg(
        stream,
        &[IoSlice::new(bytes)],
        &mut control,
        SendFlags::empty(),
    )
    .unwrap();
    assert_eq!(sent, bytes.len());
}

fn decode_matches(connection: &Connection, expected: &Sent) {
    let mut message = connection.next_message().unwrap().unwrap();
    assert_eq!(
        (message.object(), message.opcode()),
        (expected.object, expected.opcode)
    );
    let mut args = message.args(signature(expected));
    for value in &expected.values {
        match value {
            Value::Int(value) => assert_eq!(args.int().unwrap(), *value),
            Value::Uint(value) => assert_eq!(args.uint().unwrap(), *value),
            Value::Fixed(value) => {
                assert_eq!(args.fixed().unwrap(), f64::from(fixed(*value)) / 256.0);
            }
            Value::String(text) => assert_eq!(args.string().unwrap(), truncated(text)),
            Value::NullableString(text) => assert_eq!(
                args.nullable_string().unwrap(),
                text.as_deref().map(truncated)
            ),
            Value::Object(id) => assert_eq!(args.object().unwrap(), *id),
            Value::NullableObject(id) => assert_eq!(args.nullable_object().unwrap(), *id),
            Value::NewId(id) => assert_eq!(args.new_id().unwrap(), *id),
            Value::UntypedNewId {
                interface,
                version,
                id,
            } => assert_eq!(
                args.untyped_new_id().unwrap(),
                NewId {
                    interface: truncated(interface),
                    version: *version,
                    id: *id,
                }
            ),
            Value::Array(bytes) => assert_eq!(args.array().unwrap(), bytes.as_slice()),
            Value::Fd(expected) => assert_eq!(marker(&args.fd().unwrap()), *expected),
        }
    }
    args.finish().unwrap();
}

#[test]
fn writer_encodes_the_wire_format_and_any_chunking_decodes_it_back() {
    check(
        |source| {
            let sent = messages(source);
            let total = sent
                .iter()
                .map(|message| encoded(message).len())
                .filter(|len| *len <= MAX_MESSAGE_SIZE)
                .sum::<usize>();
            let mut cuts = source.vec(0..=8, |source| source.int(0..=total));
            cuts.extend([0, total]);
            cuts.sort_unstable();
            cuts.dedup();
            (sent, cuts)
        },
        |(sent, cuts)| {
            let (ours, theirs) = UnixStream::pair().unwrap();
            theirs.set_nonblocking(true).unwrap();
            let sender = Connection::new(ours);
            let mut accepted = Vec::new();
            for message in &sent {
                let fits = encoded(message).len() <= MAX_MESSAGE_SIZE;
                match write(&sender, message) {
                    Ok(()) => assert!(fits, "an oversized message was queued"),
                    Err(WireError::BadSize(_)) => assert!(!fits, "a message that fits was refused"),
                    Err(error) => panic!("unexpected {error}"),
                }
                if fits {
                    accepted.push(message);
                }
            }
            assert_eq!(sender.flush().unwrap(), Flush::Done);
            let (bytes, mut fds) = receive_all(&theirs);
            let expected: Vec<u8> = accepted
                .iter()
                .flat_map(|message| encoded(message))
                .collect();
            assert_eq!(bytes, expected);
            let sent_markers: Vec<u8> = accepted
                .iter()
                .flat_map(|message| markers(message))
                .collect();
            assert_eq!(fds.iter().map(marker).collect::<Vec<_>>(), sent_markers);

            let (feed, inbox) = UnixStream::pair().unwrap();
            let receiver = Connection::new(inbox);
            let mut ends = accepted.iter().scan(0, |end, message| {
                *end += encoded(message).len();
                Some((*end, markers(message).count()))
            });
            let mut pending = ends.next();
            let mut decoded = 0;
            for window in cuts.windows(2) {
                let (start, end) = (window[0], window[1]);
                let mut attached = 0;
                while let Some((_, count)) = pending.filter(|(at, _)| *at <= end) {
                    attached += count;
                    pending = ends.next();
                }
                let rest = fds.split_off(attached);
                send(&feed, &bytes[start..end], &fds);
                fds = rest;
                loop {
                    match receiver.fill().unwrap() {
                        Fill::Read(_) => {}
                        Fill::WouldBlock => break,
                        other => panic!("the receiver should keep reading, got {other:?}"),
                    }
                    while receiver.peek().unwrap().is_some() {
                        decode_matches(&receiver, accepted[decoded]);
                        decoded += 1;
                    }
                }
            }
            assert_eq!(decoded, accepted.len());
            assert_eq!(receiver.queued_fds(), 0);
            assert_eq!(receiver.buffered(), 0);
            assert_eq!(receiver.incoming_capacity(), INCOMING_INITIAL);
        },
    );
}
