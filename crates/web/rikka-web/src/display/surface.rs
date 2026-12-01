use std::collections::{HashMap, VecDeque};
use std::io;
use std::os::fd::{AsFd, BorrowedFd, OwnedFd};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Weak};

use rikka_gecko_protocol::display::{DeviceRect, ViewId};
use rikka_gecko_protocol::packet::Message;
use rikka_gecko_protocol::surface::{BufferId, EmbedderMessage, Format, GeckoMessage, Plane};
use rikka_picture::{ImportedFrame, ImportedPlane, Lease, SharedGpu};
use rikka_types::Rect;
use rustix::event::{PollFd, PollFlags, Timespec, poll};

use crate::display::hub::{Command, Hub};
use crate::display::socket::{Inbox, Queue, Receipt};
use crate::display::view::{Content, ViewShared, replace};

const MAX_EXTENT: u32 = 16384;
const MAX_PLANES: usize = 4;
const BYTES_PER_PIXEL: u32 = 4;

static NEXT_IDENTITY: AtomicU64 = AtomicU64::new(1);

enum Buffer {
    Dmabuf {
        identity: u64,
        width: u32,
        height: u32,
        format: Format,
        planes: Vec<Plane>,
    },
    Shm {
        width: u32,
        height: u32,
        stride: u32,
        memory: OwnedFd,
    },
}

struct Presentation {
    buffer: BufferId,
    damage: Vec<DeviceRect>,
    fence: Option<OwnedFd>,
}

pub(crate) struct Surface {
    view: ViewId,
    shared: Weak<ViewShared>,
    hub: Arc<Hub>,
    socket: OwnedFd,
    generation: u64,
    buffers: HashMap<BufferId, Buffer>,
    presentations: VecDeque<Presentation>,
    outgoing: Queue<EmbedderMessage>,
}

#[derive(Debug, thiserror::Error)]
pub(crate) enum SurfaceError {
    #[error("engine surface i/o failed: {0}")]
    Io(#[from] io::Error),
    #[error("engine sent a malformed surface packet: {0}")]
    Packet(#[from] rikka_gecko_protocol::packet::PacketError),
    #[error("engine surface closed")]
    Closed,
    #[error("engine described an invalid buffer {0}")]
    InvalidBuffer(BufferId),
    #[error("engine presented unknown buffer {0}")]
    UnknownBuffer(BufferId),
}

impl Surface {
    pub(crate) fn new(
        view: ViewId,
        shared: Weak<ViewShared>,
        hub: Arc<Hub>,
        socket: OwnedFd,
        generation: u64,
        gpu: Option<&SharedGpu>,
    ) -> Surface {
        let mut outgoing = Queue::default();
        let formats = gpu
            .filter(|gpu| gpu.render_node.is_some())
            .map(|gpu| {
                gpu.texture_formats
                    .iter()
                    .map(|format| Format {
                        fourcc: format.fourcc,
                        modifier: format.modifier,
                    })
                    .collect()
            })
            .unwrap_or_default();
        outgoing.push(EmbedderMessage::Formats { formats });
        Surface {
            view,
            shared,
            hub,
            socket,
            generation,
            buffers: HashMap::new(),
            presentations: VecDeque::new(),
            outgoing,
        }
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
        self.presentations.front()?.fence.as_ref().map(AsFd::as_fd)
    }

    pub(crate) fn release(&mut self, buffer: BufferId) {
        self.outgoing.push(EmbedderMessage::Released { buffer });
    }

    pub(crate) fn flush(&mut self) -> Result<(), SurfaceError> {
        Ok(self.outgoing.flush(self.socket.as_fd())?)
    }

    pub(crate) fn receive(&mut self, inbox: &mut Inbox) -> Result<(), SurfaceError> {
        loop {
            let message = match inbox.receive(self.socket.as_fd())? {
                Receipt::Packet { bytes, fds } => GeckoMessage::decode(bytes, fds)?,
                Receipt::Drained => break,
                Receipt::Closed => return Err(SurfaceError::Closed),
            };
            self.handle(message)?;
        }
        self.advance()
    }

    pub(crate) fn advance(&mut self) -> Result<(), SurfaceError> {
        while let Some(front) = self.presentations.front() {
            if front
                .fence
                .as_ref()
                .is_some_and(|fence| !signaled(fence.as_fd()))
            {
                break;
            }
            let Some(presentation) = self.presentations.pop_front() else {
                break;
            };
            self.show(presentation)?;
        }
        self.flush()
    }

    fn handle(&mut self, message: GeckoMessage) -> Result<(), SurfaceError> {
        match message {
            GeckoMessage::Dmabuf {
                buffer,
                width,
                height,
                format,
                planes,
            } => {
                if !within_extent(width, height) || planes.is_empty() || planes.len() > MAX_PLANES {
                    return Err(SurfaceError::InvalidBuffer(buffer));
                }
                self.buffers.insert(
                    buffer,
                    Buffer::Dmabuf {
                        identity: NEXT_IDENTITY.fetch_add(1, Ordering::Relaxed),
                        width,
                        height,
                        format,
                        planes,
                    },
                );
            }
            GeckoMessage::Shm {
                buffer,
                width,
                height,
                stride,
                memory,
            } => {
                if !valid_layout(width, height, stride) {
                    return Err(SurfaceError::InvalidBuffer(buffer));
                }
                self.buffers.insert(
                    buffer,
                    Buffer::Shm {
                        width,
                        height,
                        stride,
                        memory,
                    },
                );
            }
            GeckoMessage::Present {
                buffer,
                damage,
                fence,
            } => {
                if !self.buffers.contains_key(&buffer) {
                    return Err(SurfaceError::UnknownBuffer(buffer));
                }
                self.presentations.push_back(Presentation {
                    buffer,
                    damage,
                    fence,
                });
            }
            GeckoMessage::Destroy { buffer } => {
                self.buffers.remove(&buffer);
                self.presentations
                    .retain(|presentation| presentation.buffer != buffer);
            }
        }
        Ok(())
    }

    fn show(&mut self, presentation: Presentation) -> Result<(), SurfaceError> {
        let Some(buffer) = self.buffers.get(&presentation.buffer) else {
            return Err(SurfaceError::UnknownBuffer(presentation.buffer));
        };
        let Some(shared) = self.shared.upgrade() else {
            self.release(presentation.buffer);
            return Ok(());
        };
        match buffer {
            Buffer::Dmabuf {
                identity,
                width,
                height,
                format,
                planes,
            } => {
                let imported_planes = planes
                    .iter()
                    .map(|plane| {
                        Ok(ImportedPlane {
                            fd: plane.fd.try_clone()?,
                            offset: plane.offset,
                            stride: plane.stride,
                        })
                    })
                    .collect::<io::Result<Vec<ImportedPlane>>>()?;
                let hub = Arc::clone(&self.hub);
                let (view, generation, released) =
                    (self.view, self.generation, presentation.buffer);
                let lease = Lease::new().on_released(move || {
                    hub.command(Command::Released {
                        view,
                        generation,
                        buffer: released,
                    });
                });
                let (width, height) = (*width, *height);
                shared.imported.show(ImportedFrame {
                    buffer: *identity,
                    width,
                    height,
                    fourcc: format.fourcc,
                    modifier: format.modifier,
                    planes: imported_planes,
                    lease: Some(lease),
                    damage: partial_damage(&presentation.damage, width, height),
                    pulse: Some(shared.pulse().clone()),
                });
                shared.change(|state| {
                    replace(&mut state.content, Content::Imported { width, height })
                });
            }
            Buffer::Shm {
                width,
                height,
                stride,
                memory,
            } => {
                let (width, height) = (*width, *height);
                let rgba = read_pixels(memory.as_fd(), width, height, *stride)?;
                self.release(presentation.buffer);
                shared.feed.show(width, height, rgba);
                shared.change(|state| replace(&mut state.content, Content::Feed { width, height }));
            }
        }
        Ok(())
    }
}

fn within_extent(width: u32, height: u32) -> bool {
    (1..=MAX_EXTENT).contains(&width) && (1..=MAX_EXTENT).contains(&height)
}

fn valid_layout(width: u32, height: u32, stride: u32) -> bool {
    within_extent(width, height)
        && (width * BYTES_PER_PIXEL..=MAX_EXTENT * BYTES_PER_PIXEL).contains(&stride)
}

fn signaled(fence: BorrowedFd<'_>) -> bool {
    let mut fds = [PollFd::new(&fence, PollFlags::IN)];
    let immediately = Timespec {
        tv_sec: 0,
        tv_nsec: 0,
    };
    matches!(poll(&mut fds, Some(&immediately)), Ok(ready) if ready > 0)
}

fn partial_damage(damage: &[DeviceRect], width: u32, height: u32) -> Option<Vec<Rect>> {
    let covers = damage.iter().any(|rect| {
        rect.x <= 0
            && rect.y <= 0
            && i64::from(rect.x) + i64::from(rect.width) >= i64::from(width)
            && i64::from(rect.y) + i64::from(rect.height) >= i64::from(height)
    });
    (!damage.is_empty() && !covers).then(|| {
        damage
            .iter()
            .map(|rect| {
                Rect::new(
                    rect.x as f32,
                    rect.y as f32,
                    rect.width as f32,
                    rect.height as f32,
                )
            })
            .collect()
    })
}

fn read_pixels(
    memory: BorrowedFd<'_>,
    width: u32,
    height: u32,
    stride: u32,
) -> io::Result<Vec<u8>> {
    if !valid_layout(width, height, stride) {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            "engine pixel buffer has an invalid layout",
        ));
    }
    let length = stride as usize * height as usize;
    let mut bytes = vec![0; length];
    let mut filled = 0;
    while filled < length {
        let read = rustix::io::pread(memory, &mut bytes[filled..], filled as u64)?;
        if read == 0 {
            return Err(io::Error::new(
                io::ErrorKind::UnexpectedEof,
                "engine pixel buffer is shorter than announced",
            ));
        }
        filled += read;
    }
    let row = width as usize * BYTES_PER_PIXEL as usize;
    let mut rgba = Vec::with_capacity(row * height as usize);
    for line in bytes.chunks(stride as usize).take(height as usize) {
        for pixel in line[..row].as_chunks::<4>().0 {
            rgba.extend_from_slice(&[pixel[2], pixel[1], pixel[0], pixel[3]]);
        }
    }
    Ok(rgba)
}

pub(crate) fn read_image(memory: BorrowedFd<'_>, width: u32, height: u32) -> io::Result<Vec<u8>> {
    read_pixels(memory, width, height, width.saturating_mul(BYTES_PER_PIXEL))
}
