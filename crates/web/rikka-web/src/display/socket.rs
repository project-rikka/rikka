use std::collections::VecDeque;
use std::io::{self, IoSlice, IoSliceMut};
use std::mem::MaybeUninit;
use std::os::fd::{BorrowedFd, OwnedFd};

use rikka_gecko_protocol::packet::{MAX_FDS, MAX_PACKET, Message};
use rustix::io::Errno;
use rustix::net::{
    AddressFamily, RecvAncillaryBuffer, RecvAncillaryMessage, RecvFlags, ReturnFlags,
    SendAncillaryBuffer, SendAncillaryMessage, SendFlags, SocketFlags, SocketType, recvmsg,
    sendmsg, socketpair,
};

pub(crate) fn pair() -> io::Result<(OwnedFd, OwnedFd)> {
    Ok(socketpair(
        AddressFamily::UNIX,
        SocketType::SEQPACKET,
        SocketFlags::CLOEXEC | SocketFlags::NONBLOCK,
        None,
    )?)
}

pub(crate) enum Receipt<'a> {
    Packet { bytes: &'a [u8], fds: Vec<OwnedFd> },
    Drained,
    Closed,
}

pub(crate) struct Inbox {
    bytes: Box<[u8]>,
}

impl Inbox {
    pub(crate) fn new() -> Inbox {
        Inbox {
            bytes: vec![0; MAX_PACKET].into_boxed_slice(),
        }
    }

    pub(crate) fn receive(&mut self, socket: BorrowedFd<'_>) -> io::Result<Receipt<'_>> {
        let mut space = [MaybeUninit::uninit(); rustix::cmsg_space!(ScmRights(MAX_FDS))];
        let mut ancillary = RecvAncillaryBuffer::new(&mut space);
        let received = match recvmsg(
            socket,
            &mut [IoSliceMut::new(&mut self.bytes)],
            &mut ancillary,
            RecvFlags::CMSG_CLOEXEC | RecvFlags::DONTWAIT,
        ) {
            Ok(received) => received,
            Err(Errno::AGAIN | Errno::INTR) => return Ok(Receipt::Drained),
            Err(error) => return Err(error.into()),
        };
        let mut fds = Vec::new();
        for message in ancillary.drain() {
            if let RecvAncillaryMessage::ScmRights(rights) = message {
                fds.extend(rights);
            }
        }
        if received
            .flags
            .intersects(ReturnFlags::TRUNC | ReturnFlags::CTRUNC)
        {
            return Err(io::Error::new(
                io::ErrorKind::InvalidData,
                "engine sent a truncated packet",
            ));
        }
        if received.bytes == 0 && fds.is_empty() {
            return Ok(Receipt::Closed);
        }
        Ok(Receipt::Packet {
            bytes: &self.bytes[..received.bytes],
            fds,
        })
    }
}

pub(crate) struct Queue<M> {
    pending: VecDeque<M>,
}

impl<M> Default for Queue<M> {
    fn default() -> Queue<M> {
        Queue {
            pending: VecDeque::new(),
        }
    }
}

impl<M: Message> Queue<M> {
    pub(crate) fn push(&mut self, message: M) {
        self.pending.push_back(message);
    }

    pub(crate) fn is_empty(&self) -> bool {
        self.pending.is_empty()
    }

    pub(crate) fn flush(&mut self, socket: BorrowedFd<'_>) -> io::Result<()> {
        while let Some(message) = self.pending.front() {
            let packet = match message.encode() {
                Ok(packet) => packet,
                Err(error) => {
                    tracing::error!(%error, "failed to encode an engine packet");
                    self.pending.pop_front();
                    continue;
                }
            };
            let mut space = [MaybeUninit::uninit(); rustix::cmsg_space!(ScmRights(MAX_FDS))];
            let mut ancillary = SendAncillaryBuffer::new(&mut space);
            if !packet.fds().is_empty()
                && !ancillary.push(SendAncillaryMessage::ScmRights(packet.fds()))
            {
                return Err(io::Error::other(
                    "file descriptors exceed the ancillary space",
                ));
            }
            match sendmsg(
                socket,
                &[IoSlice::new(packet.bytes())],
                &mut ancillary,
                SendFlags::DONTWAIT | SendFlags::NOSIGNAL,
            ) {
                Ok(_) => {
                    self.pending.pop_front();
                }
                Err(Errno::AGAIN) => return Ok(()),
                Err(Errno::INTR) => {}
                Err(error) => return Err(error.into()),
            }
        }
        Ok(())
    }
}
