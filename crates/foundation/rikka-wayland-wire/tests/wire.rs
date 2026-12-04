use rustix::fd::AsFd;
use std::io::Write;
use std::os::fd::OwnedFd;
use std::os::unix::net::UnixStream;

use rikka_wayland_wire::{
    Arg, ArgType, Connection, Fill, Flush, MAX_FDS_PER_MESSAGE, Signature, WireError,
};

use crate::{marker, memfd};

fn pair() -> (Connection, UnixStream) {
    let (ours, theirs) = UnixStream::pair().unwrap();
    (Connection::new(ours), theirs)
}

fn connected() -> (Connection, Connection) {
    let (ours, theirs) = UnixStream::pair().unwrap();
    (Connection::new(ours), Connection::new(theirs))
}

fn words(words: &[u32]) -> Vec<u8> {
    words.iter().flat_map(|word| word.to_ne_bytes()).collect()
}

fn header(object: u32, opcode: u16, size: usize) -> [u32; 2] {
    [object, ((size as u32) << 16) | u32::from(opcode)]
}

fn raw(stream: &mut UnixStream, body: &[u32]) {
    let mut message = header(7, 3, 8 + body.len() * 4).to_vec();
    message.extend_from_slice(body);
    stream.write_all(&words(&message)).unwrap();
}

fn decode_error(body: &[u32], signature: Signature) -> WireError {
    let (connection, mut stream) = pair();
    raw(&mut stream, body);
    assert!(matches!(connection.fill().unwrap(), Fill::Read(_)));
    let mut message = connection.next_message().unwrap().unwrap();
    let mut args = message.args(signature);
    for arg in args.by_ref() {
        if let Err(error) = arg {
            return error;
        }
    }
    args.finish().unwrap_err()
}

#[test]
fn rejects_arguments_past_message_end() {
    assert!(matches!(
        decode_error(&[100, 0x6161_6161], &[ArgType::String]),
        WireError::Truncated
    ));
    assert!(matches!(
        decode_error(&[5], &[ArgType::Uint, ArgType::Uint]),
        WireError::Truncated
    ));
    assert!(matches!(
        decode_error(&[64, 1], &[ArgType::Array]),
        WireError::Truncated
    ));
}

#[test]
fn strings_require_utf8_and_nul() {
    let invalid = u32::from_ne_bytes([0xFF, 0xFE, 0x41, 0]);
    assert!(matches!(
        decode_error(&[4, invalid], &[ArgType::String]),
        WireError::NotUtf8
    ));
    let unterminated = u32::from_ne_bytes(*b"abcd");
    assert!(matches!(
        decode_error(&[4, unterminated], &[ArgType::String]),
        WireError::Unterminated
    ));
    assert!(matches!(
        decode_error(&[0], &[ArgType::String]),
        WireError::Null("string")
    ));
}

#[test]
fn excess_fds_fail_read() {
    let (connection, stream) = pair();
    let fds: Vec<OwnedFd> = (0..=MAX_FDS_PER_MESSAGE as u8).map(memfd).collect();
    let borrowed: Vec<_> = fds.iter().map(|fd| fd.as_fd()).collect();
    let mut space = vec![
        std::mem::MaybeUninit::<u8>::uninit();
        rustix::cmsg_space!(ScmRights(MAX_FDS_PER_MESSAGE + 1))
    ];
    let mut control = rustix::net::SendAncillaryBuffer::new(&mut space);
    assert!(control.push(rustix::net::SendAncillaryMessage::ScmRights(&borrowed)));
    let bytes = words(&header(1, 0, 8));
    rustix::net::sendmsg(
        &stream,
        &[std::io::IoSlice::new(&bytes)],
        &mut control,
        rustix::net::SendFlags::empty(),
    )
    .unwrap();
    assert!(matches!(connection.fill(), Err(WireError::TooManyFds)));
}

#[test]
fn fds_stay_ordered_across_batches() {
    let (sender, receiver) = connected();
    let per_message = 20;
    let messages = 4;
    for message in 0..messages {
        let mut writer = sender.write(3, 1);
        for index in 0..per_message {
            writer.fd(memfd((message * per_message + index) as u8).as_fd());
        }
        writer.finish().unwrap();
    }
    assert_eq!(sender.flush().unwrap(), Flush::Done);

    let signature: Vec<ArgType> = vec![ArgType::Fd; per_message];
    let signature: Signature = Box::leak(signature.into_boxed_slice());
    let mut markers = Vec::new();
    while markers.len() < per_message * messages {
        if receiver.peek().unwrap().is_none() {
            assert!(matches!(receiver.fill().unwrap(), Fill::Read(_)));
            continue;
        }
        let mut message = receiver.next_message().unwrap().unwrap();
        for arg in message.args(signature) {
            match arg.unwrap() {
                Arg::Fd(fd) => markers.push(marker(&fd)),
                other => panic!("expected an fd, got {other:?}"),
            }
        }
    }
    let expected: Vec<u8> = (0..(per_message * messages) as u8).collect();
    assert_eq!(markers, expected);
}

#[test]
fn unread_peer_hits_outgoing_limit() {
    let (sender, _silent) = connected();
    let payload = vec![0u8; 4000];
    let mut queued_bytes = 0usize;
    loop {
        let mut writer = sender.write(2, 0);
        writer.array(&payload);
        match writer.finish() {
            Ok(()) => queued_bytes += 4012,
            Err(WireError::Backlog) => break,
            Err(error) => panic!("unexpected {error}"),
        }
        if queued_bytes.is_multiple_of(64 * 4012) {
            sender.flush().unwrap();
        }
    }
    assert!(queued_bytes > 4 << 20);
    assert!(sender.pending_output() <= 4 << 20);
    assert_eq!(sender.flush().unwrap(), Flush::Pending);
}

#[test]
fn partial_write_resumes_intact() {
    let (sender, receiver) = connected();
    let payload = vec![0xA5u8; 1000];
    let messages = 3000u32;
    let carries_fd = |sequence: u32| sequence.is_multiple_of(250);
    for sequence in 0..messages {
        let mut writer = sender.write(2, 0);
        writer.uint(sequence).array(&payload);
        if carries_fd(sequence) {
            writer.fd(memfd(sequence as u8));
        }
        writer.finish().unwrap();
    }
    let mut next = 0u32;
    let mut pending = true;
    while next < messages {
        if pending {
            pending = sender.flush().unwrap() == Flush::Pending;
        }
        match receiver.fill().unwrap() {
            Fill::Read(_) | Fill::Full => {}
            Fill::WouldBlock if pending => {}
            other => panic!("the receiver should keep reading, got {other:?}"),
        }
        while let Some(mut message) = receiver.next_message().unwrap() {
            let signature: Signature = if carries_fd(next) {
                &[ArgType::Uint, ArgType::Array, ArgType::Fd]
            } else {
                &[ArgType::Uint, ArgType::Array]
            };
            let mut args = message.args(signature);
            assert_eq!(args.uint().unwrap(), next);
            assert_eq!(args.array().unwrap(), payload.as_slice());
            if carries_fd(next) {
                assert_eq!(marker(&args.fd().unwrap()), next as u8);
            }
            args.finish().unwrap();
            next += 1;
        }
    }
    assert!(!pending);
    assert_eq!(sender.pending_output(), 0);
    assert_eq!(receiver.queued_fds(), 0);
}
