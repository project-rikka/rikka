use std::io::{IoSlice, IoSliceMut};
use std::mem::MaybeUninit;
use std::os::fd::{AsFd, BorrowedFd, OwnedFd};
use std::time::Instant;

use rikka_gecko_protocol::display::{self, ViewId};
use rikka_gecko_protocol::packet::{MAX_FDS, MAX_PACKET, Message, Packet};
use rikka_gecko_protocol::surface;
use rustix::event::{PollFd, PollFlags, Timespec, poll};
use rustix::net::{
    AddressFamily, RecvAncillaryBuffer, RecvAncillaryMessage, RecvFlags, SendAncillaryBuffer,
    SendAncillaryMessage, SendFlags, SocketFlags, SocketType, recvmsg, sendmsg, socketpair,
};

use crate::support::PATIENCE;

fn send(socket: BorrowedFd<'_>, packet: &Packet<'_>) {
    let mut space = [MaybeUninit::uninit(); rustix::cmsg_space!(ScmRights(MAX_FDS))];
    let mut ancillary = SendAncillaryBuffer::new(&mut space);
    if !packet.fds().is_empty() {
        assert!(ancillary.push(SendAncillaryMessage::ScmRights(packet.fds())));
    }
    sendmsg(
        socket,
        &[IoSlice::new(packet.bytes())],
        &mut ancillary,
        SendFlags::NOSIGNAL,
    )
    .expect("the fake engine sends a packet");
}

fn receive(socket: BorrowedFd<'_>) -> (Vec<u8>, Vec<OwnedFd>) {
    let deadline = Instant::now() + PATIENCE;
    let remaining = deadline.saturating_duration_since(Instant::now());
    let timeout = Timespec::try_from(remaining).expect("patience fits a timespec");
    let mut readable = [PollFd::new(&socket, PollFlags::IN)];
    let ready = poll(&mut readable, Some(&timeout)).expect("the socket can be watched");
    assert!(ready > 0, "the runtime sent a packet in time");
    let mut bytes = vec![0; MAX_PACKET];
    let mut space = [MaybeUninit::uninit(); rustix::cmsg_space!(ScmRights(MAX_FDS))];
    let mut ancillary = RecvAncillaryBuffer::new(&mut space);
    let received = recvmsg(
        socket,
        &mut [IoSliceMut::new(&mut bytes)],
        &mut ancillary,
        RecvFlags::CMSG_CLOEXEC,
    )
    .expect("the fake engine receives a packet");
    let mut fds = Vec::new();
    for message in ancillary.drain() {
        if let RecvAncillaryMessage::ScmRights(rights) = message {
            fds.extend(rights);
        }
    }
    bytes.truncate(received.bytes);
    (bytes, fds)
}

pub(crate) struct FakeDisplay {
    socket: OwnedFd,
}

impl FakeDisplay {
    pub(crate) fn new(socket: OwnedFd) -> FakeDisplay {
        FakeDisplay { socket }
    }

    pub(crate) fn send(&self, message: &display::GeckoMessage) {
        send(
            self.socket.as_fd(),
            &message.encode().expect("message encodes"),
        );
    }

    pub(crate) fn receive(&self) -> display::EmbedderMessage {
        let (bytes, fds) = receive(self.socket.as_fd());
        display::EmbedderMessage::decode(&bytes, fds).expect("the runtime sends valid packets")
    }

    pub(crate) fn receive_until<T>(
        &self,
        mut pick: impl FnMut(display::EmbedderMessage) -> Option<T>,
    ) -> T {
        loop {
            if let Some(picked) = pick(self.receive()) {
                return picked;
            }
        }
    }

    pub(crate) fn create_view(&self, view: ViewId) {
        self.send(&display::GeckoMessage::ViewCreated { view });
    }

    pub(crate) fn surface(&self, view: ViewId) -> FakeSurface {
        let (ours, theirs) = socketpair(
            AddressFamily::UNIX,
            SocketType::SEQPACKET,
            SocketFlags::CLOEXEC,
            None,
        )
        .expect("a surface socket pair");
        self.send(&display::GeckoMessage::Surface {
            view,
            socket: theirs,
        });
        FakeSurface { socket: ours }
    }
}

pub(crate) struct FakeSurface {
    socket: OwnedFd,
}

impl FakeSurface {
    pub(crate) fn send(&self, message: &surface::GeckoMessage) {
        send(
            self.socket.as_fd(),
            &message.encode().expect("message encodes"),
        );
    }

    pub(crate) fn receive(&self) -> surface::EmbedderMessage {
        let (bytes, fds) = receive(self.socket.as_fd());
        surface::EmbedderMessage::decode(&bytes, fds).expect("the runtime sends valid packets")
    }

    pub(crate) fn is_closed(&self) -> bool {
        let (bytes, fds) = receive(self.socket.as_fd());
        bytes.is_empty() && fds.is_empty()
    }
}
