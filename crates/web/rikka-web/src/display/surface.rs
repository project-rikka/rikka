use std::collections::{HashMap, VecDeque};
use std::io;
use std::os::fd::{AsFd, BorrowedFd, OwnedFd};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Weak};
use std::time::{Duration, Instant};

use rikka_engine_protocol::messages::{
    self as wire, FrameLatched, FramePresented, FromSurface, SurfaceBuffer, SurfaceFrame,
    ToSurface, from_surface, surface_buffer, to_surface,
};
use rikka_engine_protocol::{Inbox, Packet, Queue, Receipt, memory};
use rikka_picture::{ImportedFrame, ImportedPlane, Lease, Tick};
use rikka_types::Rect;
use rustix::event::{PollFd, PollFlags, Timespec, poll};

use crate::display::hub::{Command, Hub};
use crate::display::view::{Content, ViewId, ViewShared, monotonic_nanos, replace};

const UNSEEN_PERIOD: Duration = Duration::from_millis(50);
const MAX_EXTENT: u32 = 16384;
const MAX_PLANES: usize = 4;
const BYTES_PER_PIXEL: u32 = 4;

static NEXT_IDENTITY: AtomicU64 = AtomicU64::new(1);

struct Plane {
    descriptor: OwnedFd,
    offset: u32,
    stride: u32,
}

enum Storage {
    Dmabuf {
        identity: u64,
        format: u32,
        modifier: u64,
        planes: Vec<Plane>,
    },
    Memory {
        file: OwnedFd,
        stride: u32,
    },
}

struct Buffer {
    width: u32,
    height: u32,
    storage: Storage,
}

struct Frame {
    id: u32,
    buffer: u32,
    damage: Option<wire::Rect>,
    fence: Option<OwnedFd>,
}

pub(crate) struct Surface {
    view: ViewId,
    shared: Option<Weak<ViewShared>>,
    hub: Arc<Hub>,
    socket: OwnedFd,
    generation: u64,
    buffers: HashMap<u32, Buffer>,
    arriving: VecDeque<Frame>,
    held: Vec<u32>,
    unlatched: VecDeque<u32>,
    unpresented: Vec<u32>,
    waiting_since: Option<Instant>,
    outgoing: Queue<ToSurface>,
}

#[derive(Debug, thiserror::Error)]
pub(crate) enum SurfaceError {
    #[error("engine surface i/o failed: {0}")]
    Io(#[from] io::Error),
    #[error("engine surface closed")]
    Closed,
    #[error("engine described an invalid buffer {0}")]
    InvalidBuffer(u32),
    #[error("engine showed unknown buffer {0}")]
    UnknownBuffer(u32),
}

impl Surface {
    pub(crate) fn new(
        view: ViewId,
        shared: Option<Weak<ViewShared>>,
        hub: Arc<Hub>,
        socket: OwnedFd,
        generation: u64,
    ) -> Surface {
        Surface {
            view,
            shared,
            hub,
            socket,
            generation,
            buffers: HashMap::new(),
            arriving: VecDeque::new(),
            held: Vec::new(),
            unlatched: VecDeque::new(),
            unpresented: Vec::new(),
            waiting_since: None,
            outgoing: Queue::default(),
        }
    }

    pub(crate) fn claim(&mut self, shared: Weak<ViewShared>) -> Result<(), SurfaceError> {
        self.shared = Some(shared);
        self.advance()
    }

    pub(crate) fn generation(&self) -> u64 {
        self.generation
    }

    pub(crate) fn socket(&self) -> BorrowedFd<'_> {
        self.socket.as_fd()
    }

    pub(crate) fn wants_write(&self) -> bool {
        !self.outgoing.is_empty()
    }

    pub(crate) fn fence(&self) -> Option<BorrowedFd<'_>> {
        self.shared.as_ref()?;
        self.arriving.front()?.fence.as_ref().map(AsFd::as_fd)
    }

    pub(crate) fn flush(&mut self) -> Result<(), SurfaceError> {
        Ok(self.outgoing.flush(&self.socket)?)
    }

    pub(crate) fn receive(&mut self, inbox: &mut Inbox) -> Result<(), SurfaceError> {
        loop {
            match inbox.receive::<FromSurface>(&self.socket)? {
                Receipt::Packet(packet) => self.handle(packet)?,
                Receipt::Drained => break,
                Receipt::Closed => return Err(SurfaceError::Closed),
            }
        }
        self.advance()
    }

    pub(crate) fn advance(&mut self) -> Result<(), SurfaceError> {
        while self.shared.is_some()
            && self
                .arriving
                .front()
                .is_some_and(|frame| frame.fence.as_ref().is_none_or(signaled))
        {
            if let Some(frame) = self.arriving.pop_front() {
                self.show(&frame)?;
            }
        }
        self.flush()
    }

    pub(crate) fn released(&mut self, frame: u32) -> Result<(), SurfaceError> {
        self.held.retain(|held| *held != frame);
        self.latch()?;
        self.flush()
    }

    pub(crate) fn presented(&mut self, tick: Tick) -> Result<(), SurfaceError> {
        self.present(
            monotonic_nanos(tick.at),
            u64::try_from(tick.period.as_nanos()).unwrap_or(0),
        )
    }

    pub(crate) fn hidden(&mut self) -> Result<(), SurfaceError> {
        self.present(0, 0)
    }

    pub(crate) fn unseen_at(&self) -> Option<Instant> {
        let shared = self.shared.as_ref()?.upgrade()?;
        let waiting_since = self.waiting_since.filter(|_| shared.draws_unseen())?;
        Some(waiting_since + UNSEEN_PERIOD)
    }

    pub(crate) fn pass_unseen(&mut self) -> Result<(), SurfaceError> {
        let newest = self.held.last().copied();
        self.held.retain(|held| Some(*held) == newest);
        self.latch()?;
        self.hidden()
    }

    fn present(&mut self, time: u64, refresh: u64) -> Result<(), SurfaceError> {
        self.waiting_since = None;
        let latest = self.unpresented.last().copied();
        for frame in std::mem::take(&mut self.unpresented) {
            let seen = Some(frame) == latest;
            self.reply(to_surface::Message::Presented(FramePresented {
                frame,
                time: if seen { time } else { 0 },
                refresh: if seen { refresh } else { 0 },
            }))?;
        }
        self.flush()
    }

    fn latch(&mut self) -> Result<(), SurfaceError> {
        while let Some(frame) = self
            .unlatched
            .front()
            .copied()
            .filter(|frame| self.held.iter().all(|held| held == frame))
        {
            self.unlatched.pop_front();
            self.reply(to_surface::Message::Latched(FrameLatched {
                frame,
                release_fd: None,
            }))?;
            if self.held.contains(&frame) {
                break;
            }
        }
        Ok(())
    }

    fn reply(&mut self, message: to_surface::Message) -> Result<(), SurfaceError> {
        Ok(self.outgoing.push(Packet::new(ToSurface {
            message: Some(message),
        }))?)
    }

    fn handle(&mut self, mut packet: Packet<FromSurface>) -> Result<(), SurfaceError> {
        match packet.message.message.take() {
            Some(from_surface::Message::Buffer(buffer)) => {
                let id = buffer.buffer;
                let buffer =
                    read_buffer(buffer, &mut packet).ok_or(SurfaceError::InvalidBuffer(id))?;
                self.buffers.insert(id, buffer);
            }
            Some(from_surface::Message::BufferDropped(dropped)) => {
                self.buffers.remove(&dropped.buffer);
            }
            Some(from_surface::Message::Frame(SurfaceFrame {
                frame,
                buffer,
                damage,
                fence_fd,
                ..
            })) => {
                if !self.buffers.contains_key(&buffer) {
                    return Err(SurfaceError::UnknownBuffer(buffer));
                }
                self.arriving.push_back(Frame {
                    id: frame,
                    buffer,
                    damage,
                    fence: fence_fd.and_then(|index| packet.take(index)),
                });
            }
            None => {}
        }
        Ok(())
    }

    fn show(&mut self, frame: &Frame) -> Result<(), SurfaceError> {
        let buffer = self
            .buffers
            .get(&frame.buffer)
            .ok_or(SurfaceError::UnknownBuffer(frame.buffer))?;
        let (width, height) = (buffer.width, buffer.height);
        self.unlatched.push_back(frame.id);
        self.unpresented.push(frame.id);
        self.waiting_since.get_or_insert_with(Instant::now);
        if let Some(shared) = self.shared.as_ref().and_then(Weak::upgrade) {
            let content = match &buffer.storage {
                Storage::Dmabuf {
                    identity,
                    format,
                    modifier,
                    planes,
                } => {
                    let planes = planes
                        .iter()
                        .map(|plane| {
                            Ok(ImportedPlane {
                                fd: plane.descriptor.try_clone()?,
                                offset: plane.offset,
                                stride: plane.stride,
                            })
                        })
                        .collect::<io::Result<Vec<ImportedPlane>>>()?;
                    let hub = Arc::clone(&self.hub);
                    let (view, generation, id) = (self.view, self.generation, frame.id);
                    self.held.push(id);
                    shared.imported.show(ImportedFrame {
                        buffer: *identity,
                        width,
                        height,
                        fourcc: *format,
                        modifier: *modifier,
                        planes,
                        lease: Some(Lease::new().on_released(move || {
                            hub.command(Command::Released {
                                view,
                                generation,
                                frame: id,
                            });
                        })),
                        damage: partial_damage(frame.damage, width, height),
                        pulse: Some(shared.pulse().clone()),
                    });
                    Content::Imported { width, height }
                }
                Storage::Memory { file, stride } => {
                    let pixels = read_pixels(file, width, height, *stride)?;
                    shared.feed.show(width, height, pixels);
                    Content::Feed { width, height }
                }
            };
            shared.change(|state| replace(&mut state.content, content));
        }
        self.latch()
    }
}

fn read_buffer(buffer: SurfaceBuffer, packet: &mut Packet<FromSurface>) -> Option<Buffer> {
    let (width, height) = (buffer.width, buffer.height);
    if !(1..=MAX_EXTENT).contains(&width) || !(1..=MAX_EXTENT).contains(&height) {
        return None;
    }
    let storage = match buffer.storage? {
        surface_buffer::Storage::Dmabuf(dmabuf) => {
            if !(1..=MAX_PLANES).contains(&dmabuf.planes.len()) {
                return None;
            }
            Storage::Dmabuf {
                identity: NEXT_IDENTITY.fetch_add(1, Ordering::Relaxed),
                format: dmabuf.format,
                modifier: dmabuf.modifier,
                planes: dmabuf
                    .planes
                    .iter()
                    .map(|plane| {
                        Some(Plane {
                            descriptor: packet.take(plane.fd)?,
                            offset: plane.offset,
                            stride: plane.stride,
                        })
                    })
                    .collect::<Option<Vec<Plane>>>()?,
            }
        }
        surface_buffer::Storage::Memory(memory) => {
            let row = width * BYTES_PER_PIXEL;
            if !(row..=MAX_EXTENT * BYTES_PER_PIXEL).contains(&memory.stride) {
                return None;
            }
            Storage::Memory {
                file: packet.take(memory.fd)?,
                stride: memory.stride,
            }
        }
    };
    Some(Buffer {
        width,
        height,
        storage,
    })
}

fn signaled(fence: &OwnedFd) -> bool {
    let mut fds = [PollFd::new(fence, PollFlags::IN)];
    let immediately = Timespec {
        tv_sec: 0,
        tv_nsec: 0,
    };
    matches!(poll(&mut fds, Some(&immediately)), Ok(ready) if ready > 0)
}

fn partial_damage(damage: Option<wire::Rect>, width: u32, height: u32) -> Option<Vec<Rect>> {
    let damage = damage.filter(|damage| {
        damage.x > 0 || damage.y > 0 || damage.width < width || damage.height < height
    })?;
    Some(vec![Rect::new(
        damage.x as f32,
        damage.y as f32,
        damage.width as f32,
        damage.height as f32,
    )])
}

pub(crate) fn read_pixels(
    file: &OwnedFd,
    width: u32,
    height: u32,
    stride: u32,
) -> io::Result<Vec<u8>> {
    let bytes = memory::read_prefix(file, stride as usize * height as usize)?;
    let row = (width * BYTES_PER_PIXEL) as usize;
    let mut rgba = Vec::with_capacity(row * height as usize);
    for line in bytes.chunks_exact(stride as usize) {
        for [blue, green, red, alpha] in line[..row].as_chunks::<4>().0 {
            rgba.extend_from_slice(&[*red, *green, *blue, *alpha]);
        }
    }
    Ok(rgba)
}

pub(crate) fn read_bitmap(
    bitmap: &wire::Bitmap,
    descriptor: Option<OwnedFd>,
) -> io::Result<Vec<u8>> {
    if !(1..=MAX_EXTENT).contains(&bitmap.width) || !(1..=MAX_EXTENT).contains(&bitmap.height) {
        return Err(io::ErrorKind::InvalidData.into());
    }
    let file = descriptor.ok_or(io::ErrorKind::InvalidData)?;
    read_pixels(
        &file,
        bitmap.width,
        bitmap.height,
        bitmap.width * BYTES_PER_PIXEL,
    )
}
