use std::fmt;
use std::io::{self, IoSliceMut};
use std::net::{IpAddr, SocketAddr};
use std::os::fd::AsRawFd;
use std::pin::Pin;
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::task::{Context, Poll, ready};
use std::{mem, ptr};

use quinn::udp::{RecvMeta, Transmit, UdpSocketState};
use quinn::{AsyncUdpSocket, UdpPoller};
use socket2::SockAddr;
use tokio::io::Interest;
use tokio::net::UdpSocket;

const INTERACTIVE_VIDEO: libc::c_int = 0x88;
const CONTROL_BYTES: usize = 128;

#[derive(Debug)]
pub(crate) struct MarkedSocket {
    io: UdpSocket,
    state: UdpSocketState,
    segments: AtomicUsize,
}

type Waiting = Pin<Box<dyn Future<Output = io::Result<()>> + Send + Sync>>;

struct Writable {
    socket: Arc<MarkedSocket>,
    waiting: Option<Waiting>,
}

#[repr(align(8))]
struct Control([u8; CONTROL_BYTES]);

impl MarkedSocket {
    pub(crate) fn new(socket: std::net::UdpSocket) -> io::Result<Arc<MarkedSocket>> {
        let state = UdpSocketState::new((&socket).into())?;
        Ok(Arc::new(MarkedSocket {
            segments: AtomicUsize::new(state.max_gso_segments()),
            state,
            io: UdpSocket::from_std(socket)?,
        }))
    }

    fn send(&self, transmit: &Transmit<'_>) -> io::Result<()> {
        loop {
            let error = match send_marked(self.io.as_raw_fd(), transmit) {
                Ok(()) => return Ok(()),
                Err(error) => error,
            };
            match error.raw_os_error() {
                Some(libc::EINTR) => {}
                Some(libc::EAGAIN) => return Err(error),
                Some(libc::EMSGSIZE) => return Ok(()),
                code => {
                    let refused = matches!(code, Some(libc::EIO | libc::EINVAL));
                    if refused && transmit.segment_size.is_some() {
                        self.segments.store(1, Ordering::Relaxed);
                    }
                    tracing::debug!(to = %transmit.destination, "cannot send a packet: {error}");
                    return Ok(());
                }
            }
        }
    }
}

impl AsyncUdpSocket for MarkedSocket {
    fn create_io_poller(self: Arc<Self>) -> Pin<Box<dyn UdpPoller>> {
        Box::pin(Writable {
            socket: self,
            waiting: None,
        })
    }

    fn try_send(&self, transmit: &Transmit<'_>) -> io::Result<()> {
        self.io.try_io(Interest::WRITABLE, || self.send(transmit))
    }

    fn poll_recv(
        &self,
        context: &mut Context<'_>,
        buffers: &mut [IoSliceMut<'_>],
        meta: &mut [RecvMeta],
    ) -> Poll<io::Result<usize>> {
        loop {
            ready!(self.io.poll_recv_ready(context))?;
            let received = self.io.try_io(Interest::READABLE, || {
                self.state.recv((&self.io).into(), buffers, meta)
            });
            if let Ok(count) = received {
                return Poll::Ready(Ok(count));
            }
        }
    }

    fn local_addr(&self) -> io::Result<SocketAddr> {
        self.io.local_addr()
    }

    fn max_transmit_segments(&self) -> usize {
        self.segments.load(Ordering::Relaxed)
    }

    fn max_receive_segments(&self) -> usize {
        self.state.gro_segments()
    }

    fn may_fragment(&self) -> bool {
        self.state.may_fragment()
    }
}

impl UdpPoller for Writable {
    fn poll_writable(mut self: Pin<&mut Self>, context: &mut Context<'_>) -> Poll<io::Result<()>> {
        let socket = Arc::clone(&self.socket);
        let waiting = self
            .waiting
            .get_or_insert_with(|| Box::pin(async move { socket.io.writable().await }));
        let writable = ready!(waiting.as_mut().poll(context));
        self.waiting = None;
        Poll::Ready(writable)
    }
}

impl fmt::Debug for Writable {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.debug_struct("Writable").finish_non_exhaustive()
    }
}

fn send_marked(socket: libc::c_int, transmit: &Transmit<'_>) -> io::Result<()> {
    let to = SockAddr::from(transmit.destination);
    let mut contents = libc::iovec {
        iov_base: transmit.contents.as_ptr().cast_mut().cast(),
        iov_len: transmit.contents.len(),
    };
    let mut control = Control([0; CONTROL_BYTES]);
    let mut message: libc::msghdr = unsafe { mem::zeroed() };
    message.msg_name = to.as_ptr().cast_mut().cast();
    message.msg_namelen = to.len();
    message.msg_iov = &raw mut contents;
    message.msg_iovlen = 1;
    message.msg_control = control.0.as_mut_ptr().cast();
    message.msg_controllen = CONTROL_BYTES;
    let mut written = Written::new(&message);

    let class = INTERACTIVE_VIDEO | transmit.ecn.map_or(0, |ecn| ecn as libc::c_int);
    match transmit.destination.ip().to_canonical() {
        IpAddr::V4(_) => written.push(libc::IPPROTO_IP, libc::IP_TOS, class),
        IpAddr::V6(_) => written.push(libc::IPPROTO_IPV6, libc::IPV6_TCLASS, class),
    }
    if let Some(segment) = transmit
        .segment_size
        .filter(|segment| *segment < transmit.contents.len())
    {
        written.push(libc::SOL_UDP, libc::UDP_SEGMENT, segment as u16);
    }
    match transmit.src_ip {
        Some(IpAddr::V4(from)) => written.push(
            libc::IPPROTO_IP,
            libc::IP_PKTINFO,
            libc::in_pktinfo {
                ipi_ifindex: 0,
                ipi_spec_dst: libc::in_addr {
                    s_addr: u32::from_ne_bytes(from.octets()),
                },
                ipi_addr: libc::in_addr { s_addr: 0 },
            },
        ),
        Some(IpAddr::V6(from)) => written.push(
            libc::IPPROTO_IPV6,
            libc::IPV6_PKTINFO,
            libc::in6_pktinfo {
                ipi6_addr: libc::in6_addr {
                    s6_addr: from.octets(),
                },
                ipi6_ifindex: 0,
            },
        ),
        None => {}
    }
    message.msg_controllen = written.bytes;

    match unsafe { libc::sendmsg(socket, &raw const message, 0) } {
        0.. => Ok(()),
        _ => Err(io::Error::last_os_error()),
    }
}

struct Written {
    next: *mut libc::cmsghdr,
    message: *const libc::msghdr,
    bytes: usize,
}

impl Written {
    fn new(message: &libc::msghdr) -> Written {
        Written {
            next: unsafe { libc::CMSG_FIRSTHDR(message) },
            message,
            bytes: 0,
        }
    }

    fn push<T: Copy>(&mut self, level: libc::c_int, kind: libc::c_int, value: T) {
        let length = mem::size_of::<T>() as libc::c_uint;
        let space = unsafe { libc::CMSG_SPACE(length) } as usize;
        assert!(
            self.bytes + space <= CONTROL_BYTES && !self.next.is_null(),
            "the control buffer holds every option of one packet"
        );
        unsafe {
            (*self.next).cmsg_level = level;
            (*self.next).cmsg_type = kind;
            (*self.next).cmsg_len = libc::CMSG_LEN(length) as usize;
            ptr::write_unaligned(libc::CMSG_DATA(self.next).cast::<T>(), value);
            self.next = libc::CMSG_NXTHDR(self.message, self.next);
        }
        self.bytes += space;
    }
}
