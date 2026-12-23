use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::thread::JoinHandle;
use std::time::Duration;

use rikka_capture::{
    CaptureBuffer, CaptureEvent, Constraints, Error, FrameFailure, Frames, Region, Screen, Source,
};
use rikka_picture::{ImportedFrame, ImportedPlane, Lease, SharedGpu};
use rikka_types::Rect;
use rikka_worker::{EventFd, EventNotifier, event_fd};
use rustix::fs::makedev;

use crate::frame::Frame;
use crate::shot::CURSOR;
use crate::watcher::{Event, Watcher};

const BUFFERS: usize = 3;

const MAX_CONSECUTIVE_FAILURES: u32 = 8;

static NEXT_IDENTITY: AtomicU64 = AtomicU64::new(1);

pub(crate) struct FrameStream {
    alarm: Option<Arc<Alarm>>,
    thread: Option<JoinHandle<()>>,
}

struct Alarm {
    stopped: AtomicBool,
    notifier: EventNotifier,
}

impl Alarm {
    fn ring(&self) {
        if let Err(error) = self.notifier.notify() {
            tracing::warn!(%error, "failed to wake the screen stream");
        }
    }
}

impl FrameStream {
    pub(crate) fn start(socket: PathBuf, watcher: Watcher) -> FrameStream {
        let started = event_fd().and_then(|(notifier, wake)| {
            let alarm = Arc::new(Alarm {
                stopped: AtomicBool::new(false),
                notifier,
            });
            let thread = std::thread::Builder::new()
                .name("rikka-computer-capture".into())
                .spawn({
                    let (alarm, watcher) = (Arc::clone(&alarm), watcher.clone());
                    move || {
                        if let Err(error) = stream(&socket, &watcher, &alarm, &wake) {
                            tracing::debug!(%error, "the screen stream ended");
                            watcher.notify(Event::Disconnected);
                        }
                    }
                })?;
            Ok((alarm, thread))
        });
        match started {
            Ok((alarm, thread)) => FrameStream {
                alarm: Some(alarm),
                thread: Some(thread),
            },
            Err(error) => {
                tracing::warn!(%error, "failed to start the screen stream");
                watcher.notify(Event::Disconnected);
                FrameStream {
                    alarm: None,
                    thread: None,
                }
            }
        }
    }
}

impl Drop for FrameStream {
    fn drop(&mut self) {
        if let Some(alarm) = &self.alarm {
            alarm.stopped.store(true, Ordering::Release);
            alarm.ring();
        }
        if let Some(thread) = self.thread.take()
            && thread.join().is_err()
        {
            tracing::warn!("capture thread panicked");
        }
    }
}

impl std::fmt::Debug for FrameStream {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter
            .debug_struct("FrameStream")
            .finish_non_exhaustive()
    }
}

struct Slot {
    buffer: CaptureBuffer,
    identity: u64,
    lent: Arc<AtomicBool>,
}

impl Slot {
    fn new(buffer: CaptureBuffer) -> Slot {
        Slot {
            buffer,
            identity: NEXT_IDENTITY.fetch_add(1, Ordering::Relaxed),
            lent: Arc::default(),
        }
    }

    fn frame(&self, damage: Option<Vec<Rect>>, alarm: &Arc<Alarm>) -> std::io::Result<Frame> {
        let (width, height) = (self.buffer.width(), self.buffer.height());
        if let Some(rgba) = self.buffer.to_rgba() {
            return Ok(Frame::Pixels {
                width,
                height,
                rgba,
            });
        }
        let planes = self
            .buffer
            .planes()
            .into_iter()
            .map(|plane| {
                Ok(ImportedPlane {
                    fd: plane.fd.try_clone_to_owned()?,
                    offset: plane.offset,
                    stride: plane.stride,
                })
            })
            .collect::<std::io::Result<Vec<ImportedPlane>>>()?;
        self.lent.store(true, Ordering::Release);
        let (lent, alarm) = (Arc::clone(&self.lent), Arc::clone(alarm));
        Ok(Frame::Shared(ImportedFrame {
            buffer: self.identity,
            width,
            height,
            fourcc: self.buffer.format().fourcc(),
            modifier: self.buffer.modifier().unwrap_or_default(),
            planes,
            lease: Some(Lease::new().on_released(move || {
                lent.store(false, Ordering::Release);
                alarm.ring();
            })),
            damage,
            pulse: None,
        }))
    }
}

struct Stream {
    screen: Screen,
    frames: Frames,
    slots: Vec<Slot>,
    generation: u64,
    capturing: Option<usize>,
    follows: bool,
    failures: u32,
}

fn stream(
    socket: &Path,
    watcher: &Watcher,
    alarm: &Arc<Alarm>,
    wake: &EventFd,
) -> rikka_capture::Result<()> {
    let mut screen = Screen::connect_to(socket)?;
    let mut frames = screen.frames(&Source::FirstOutput, CURSOR)?;
    screen.negotiate(&mut frames)?;
    let mut stream = Stream {
        screen,
        frames,
        slots: Vec::new(),
        generation: 0,
        capturing: None,
        follows: false,
        failures: 0,
    };
    while !alarm.stopped.load(Ordering::Acquire) {
        stream.request()?;
        stream
            .screen
            .dispatch_with(|fd| wake.wait_readable(fd, None))?;
        wake.drain();
        for event in stream.frames.events() {
            if let Some(frame) = stream.heard(event, alarm)? {
                watcher.notify(Event::Frame(frame));
            }
        }
    }
    Ok(())
}

impl Stream {
    fn request(&mut self) -> rikka_capture::Result<()> {
        if self.capturing.is_some() {
            return Ok(());
        }
        if self.generation != self.frames.generation() {
            let constraints = self.frames.constraints();
            self.slots.clear();
            self.slots = allocated(&mut self.screen, &constraints)?;
            self.generation = constraints.generation;
            self.follows = false;
        }
        let free = self
            .slots
            .iter()
            .position(|slot| !slot.lent.load(Ordering::Acquire));
        if let Some(index) = free {
            self.frames.capture(&self.slots[index].buffer)?;
            self.capturing = Some(index);
        }
        Ok(())
    }

    fn heard(
        &mut self,
        event: CaptureEvent,
        alarm: &Arc<Alarm>,
    ) -> rikka_capture::Result<Option<Frame>> {
        match event {
            CaptureEvent::Ready(ready) => {
                let Some(index) = self.capturing.take() else {
                    return Ok(None);
                };
                let follows = std::mem::replace(&mut self.follows, true);
                self.failures = 0;
                let damage = (follows && !ready.damage.is_empty())
                    .then(|| ready.damage.iter().map(damaged).collect());
                Ok(Some(self.slots[index].frame(damage, alarm)?))
            }
            CaptureEvent::ConstraintsChanged => Ok(None),
            CaptureEvent::Failed(FrameFailure::Stopped) | CaptureEvent::Stopped => {
                Err(Error::Stopped)
            }
            CaptureEvent::Failed(FrameFailure::BufferConstraints | FrameFailure::Unknown) => {
                self.capturing = None;
                self.follows = false;
                self.failures += 1;
                match self.failures < MAX_CONSECUTIVE_FAILURES {
                    true => Ok(None),
                    false => Err(Error::Failed("the compositor keeps failing to draw frames")),
                }
            }
        }
    }
}

fn damaged(region: &Region) -> Rect {
    Rect::new(
        region.x as f32,
        region.y as f32,
        region.width as f32,
        region.height as f32,
    )
}

fn allocated(screen: &mut Screen, constraints: &Constraints) -> rikka_capture::Result<Vec<Slot>> {
    match shared(screen, constraints) {
        Ok(slots) => return Ok(slots),
        Err(error) => tracing::info!(%error, "the machine's screen is copied through memory"),
    }
    let format = constraints.best_shm().ok_or(Error::NoFormat)?;
    let buffer = screen.shm_buffer(format, constraints.width, constraints.height)?;
    Ok(vec![Slot::new(buffer)])
}

fn shared(screen: &mut Screen, constraints: &Constraints) -> rikka_capture::Result<Vec<Slot>> {
    let gpu = SharedGpu::wait(Duration::ZERO).ok_or(Error::NoSharedBuffer)?;
    let ours = constraints.dmabuf.as_ref().is_some_and(|offered| {
        [gpu.render_node, gpu.primary_node]
            .into_iter()
            .flatten()
            .any(|(major, minor)| makedev(major, minor) == offered.device)
    });
    if !ours {
        return Err(Error::NoSharedBuffer);
    }
    let buffers = screen.shared_buffers(constraints, &gpu.texture_formats, BUFFERS)?;
    Ok(buffers.into_iter().map(Slot::new).collect())
}
