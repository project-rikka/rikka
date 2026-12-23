use std::collections::VecDeque;
use std::io::{self, IoSlice, IoSliceMut};
use std::marker::PhantomData;
use std::mem::MaybeUninit;
use std::os::fd::{AsFd, BorrowedFd, OwnedFd};

use prost::Message;
use rustix::io::Errno;
use rustix::net::{
    AddressFamily, RecvAncillaryBuffer, RecvAncillaryMessage, RecvFlags, ReturnFlags,
    SendAncillaryBuffer, SendAncillaryMessage, SendFlags, SocketFlags, SocketType, recvmsg,
    sendmsg, socketpair,
};

use crate::packet::{Encoded, MAX_BODY, MAX_DESCRIPTORS, Packet};

pub fn pair() -> io::Result<(OwnedFd, OwnedFd)> {
    Ok(socketpair(
        AddressFamily::UNIX,
        SocketType::SEQPACKET,
        SocketFlags::CLOEXEC | SocketFlags::NONBLOCK,
        None,
    )?)
}

#[derive(Debug)]
pub enum Receipt<M> {
    Packet(Packet<M>),
    Drained,
    Closed,
}

#[derive(Debug)]
pub struct Inbox {
    bytes: Box<[u8]>,
}

impl Default for Inbox {
    fn default() -> Inbox {
        Inbox {
            bytes: vec![0; MAX_BODY + 1].into_boxed_slice(),
        }
    }
}

impl Inbox {
    pub fn receive<M: Message + Default>(&mut self, socket: impl AsFd) -> io::Result<Receipt<M>> {
        let mut space = [MaybeUninit::uninit(); rustix::cmsg_space!(ScmRights(MAX_DESCRIPTORS))];
        let mut ancillary = RecvAncillaryBuffer::new(&mut space);
        let received = match recvmsg(
            socket,
            &mut [IoSliceMut::new(&mut self.bytes)],
            &mut ancillary,
            RecvFlags::CMSG_CLOEXEC | RecvFlags::DONTWAIT,
        ) {
            Ok(received) => received,
            Err(Errno::AGAIN | Errno::INTR) => return Ok(Receipt::Drained),
            Err(Errno::CONNRESET) => return Ok(Receipt::Closed),
            Err(error) => return Err(error.into()),
        };
        let mut descriptors = Vec::new();
        for message in ancillary.drain() {
            if let RecvAncillaryMessage::ScmRights(rights) = message {
                descriptors.extend(rights);
            }
        }
        if received
            .flags
            .intersects(ReturnFlags::TRUNC | ReturnFlags::CTRUNC)
        {
            return Err(invalid("truncated packet"));
        }
        if received.bytes == 0 && descriptors.is_empty() {
            return Ok(Receipt::Closed);
        }
        Packet::decode(&self.bytes[..received.bytes], descriptors)
            .map(Receipt::Packet)
            .map_err(invalid)
    }
}

#[derive(Debug)]
pub struct Queue<M> {
    pending: VecDeque<Encoded>,
    messages: PhantomData<fn(M)>,
}

impl<M> Default for Queue<M> {
    fn default() -> Queue<M> {
        Queue {
            pending: VecDeque::new(),
            messages: PhantomData,
        }
    }
}

impl<M: Message + Default> Queue<M> {
    pub fn push(&mut self, packet: Packet<M>) -> io::Result<()> {
        self.pending.push_back(packet.encode()?);
        Ok(())
    }

    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.pending.is_empty()
    }

    pub fn flush(&mut self, socket: impl AsFd) -> io::Result<()> {
        while let Some(packet) = self.pending.front() {
            let descriptors: Vec<BorrowedFd<'_>> =
                packet.descriptors.iter().map(AsFd::as_fd).collect();
            let mut space =
                [MaybeUninit::uninit(); rustix::cmsg_space!(ScmRights(MAX_DESCRIPTORS))];
            let mut ancillary = SendAncillaryBuffer::new(&mut space);
            if !descriptors.is_empty() {
                ancillary.push(SendAncillaryMessage::ScmRights(&descriptors));
            }
            match sendmsg(
                &socket,
                &[IoSlice::new(&packet.bytes)],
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

fn invalid(error: impl Into<Box<dyn std::error::Error + Send + Sync>>) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, error)
}
