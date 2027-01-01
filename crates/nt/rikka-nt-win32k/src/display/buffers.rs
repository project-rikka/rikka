use std::io;
use std::os::fd::AsFd as _;
use std::ptr::NonNull;

use rikka_wayland_client::Route;
use rikka_wayland_client::wl_buffer::WlBuffer;
use rikka_wayland_client::wl_shm::{self, WlShm};
use rustix::fs::MemfdFlags;
use rustix::mm::{MapFlags, ProtFlags};

use super::Contents;
use crate::geometry::{Point, Rect};

const MEMORY_NAME: &str = "rikka-nt-window";
const BUFFER_LIMIT: usize = 3;
const PIXEL_LEN: usize = 4;
const SIDE_LIMIT: i32 = 16384;

fn bounded(side: i32) -> i32 {
    side.clamp(1, SIDE_LIMIT)
}

#[derive(Debug)]
pub(super) struct Buffer {
    buffer: WlBuffer,
    pixels: NonNull<u32>,
    len: usize,
    is_busy: bool,
    stale: Rect,
}

unsafe impl Send for Buffer {}

impl Buffer {
    pub(super) fn new(
        shm: &WlShm,
        route: &Route,
        width: i32,
        height: i32,
        has_alpha: bool,
    ) -> io::Result<Self> {
        let stride = width as usize * PIXEL_LEN;
        let len = stride * height as usize;
        let memory = rustix::fs::memfd_create(MEMORY_NAME, MemfdFlags::CLOEXEC)?;
        rustix::fs::ftruncate(&memory, len as u64)?;
        let pixels = unsafe {
            rustix::mm::mmap(
                std::ptr::null_mut(),
                len,
                ProtFlags::READ | ProtFlags::WRITE,
                MapFlags::SHARED,
                &memory,
                0,
            )
        }?;
        let size = i32::try_from(len).map_err(io::Error::other)?;
        let pool = shm.via(route).create_pool(memory.as_fd(), size);
        let format = if has_alpha {
            wl_shm::Format::Argb8888
        } else {
            wl_shm::Format::Xrgb8888
        };
        let buffer = pool.create_buffer(0, width, height, stride as i32, format);
        pool.destroy();
        Ok(Self {
            buffer,
            pixels: NonNull::new(pixels.cast()).ok_or_else(|| io::Error::other("null mapping"))?,
            len,
            is_busy: false,
            stale: Rect::from_size(0, 0, width, height),
        })
    }

    pub(super) fn wayland(&self) -> &WlBuffer {
        &self.buffer
    }

    pub(super) fn fill(&mut self, pixels: &[u32]) {
        let len = pixels.len().min(self.len / PIXEL_LEN);
        let to = unsafe { std::slice::from_raw_parts_mut(self.pixels.as_ptr(), len) };
        to.copy_from_slice(&pixels[..len]);
    }
}

impl Drop for Buffer {
    fn drop(&mut self) {
        self.buffer.destroy();
        let unmapped = unsafe { rustix::mm::munmap(self.pixels.as_ptr().cast(), self.len) };
        if let Err(error) = unmapped {
            tracing::debug!(%error, "failed to unmap window buffer");
        }
    }
}

#[derive(Debug)]
pub(super) struct Buffers {
    all: Vec<Buffer>,
    width: i32,
    height: i32,
    has_alpha: bool,
    is_blank: bool,
}

impl Buffers {
    pub(super) fn new(width: i32, height: i32, has_alpha: bool, is_blank: bool) -> Self {
        Self {
            all: Vec::new(),
            width: bounded(width),
            height: bounded(height),
            has_alpha: has_alpha || is_blank,
            is_blank,
        }
    }

    pub(super) fn is_for(&self, width: i32, height: i32, has_alpha: bool, is_blank: bool) -> bool {
        (self.width, self.height, self.has_alpha, self.is_blank)
            == (
                bounded(width),
                bounded(height),
                has_alpha || is_blank,
                is_blank,
            )
    }

    pub(super) fn release(&mut self, released: &WlBuffer) -> bool {
        for buffer in &mut self.all {
            if buffer.buffer == *released {
                buffer.is_busy = false;
                return true;
            }
        }
        false
    }

    pub(super) fn damage(&mut self, area: &Rect) {
        for buffer in &mut self.all {
            buffer.stale = buffer.stale.union(area);
        }
    }

    pub(super) fn filled(
        &mut self,
        shm: &WlShm,
        route: &Route,
        contents: &Contents,
    ) -> io::Result<Option<WlBuffer>> {
        let (part, look) = (&contents.part, &contents.look);
        let free = match self.all.iter().position(|buffer| !buffer.is_busy) {
            Some(free) => free,
            None if self.all.len() < BUFFER_LIMIT => {
                let fresh = Buffer::new(shm, route, self.width, self.height, self.has_alpha)?;
                self.all.push(fresh);
                self.all.len() - 1
            }
            None => return Ok(None),
        };
        let buffer = &mut self.all[free];
        let bounds = Rect::from_size(0, 0, self.width, self.height);
        let stale = buffer.stale.intersection(&bounds);
        let surface = contents.surface.lock();
        for y in stale.top..stale.bottom {
            let Some(row) = surface.row32(part.top + y) else {
                break;
            };
            let start = (part.left + stale.left).max(0) as usize;
            let end = ((part.left + stale.right).max(0) as usize).min(row.len());
            if start >= end {
                continue;
            }
            let at = (y * self.width + stale.left) as usize;
            let to = unsafe {
                std::slice::from_raw_parts_mut(buffer.pixels.as_ptr().add(at), end - start)
            };
            if self.is_blank {
                to.fill(0);
                continue;
            }
            if look.is_copied() {
                to.copy_from_slice(&row[start..end]);
                continue;
            }
            for (x, (to, pixel)) in (start..end).zip(to.iter_mut().zip(&row[start..end])) {
                let at = Point {
                    x: x as i32,
                    y: part.top + y,
                };
                *to = look.shade(*pixel, at);
            }
        }
        drop(surface);
        buffer.stale = Rect::default();
        buffer.is_busy = true;
        Ok(Some(buffer.buffer.clone()))
    }
}
