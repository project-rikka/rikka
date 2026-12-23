use std::collections::HashMap;
use std::io;
use std::sync::atomic::{AtomicU64, Ordering};

use rikka_compositor_geometry::Rect;
use rikka_compositor_pixels::area_to_rgba;
use rikka_compositor_reactor::Sender;
use rikka_compositor_surface::{
    BufferContent, BufferId, Dmabuf, Rgba, ShmBuffer, SurfaceDamage, SurfaceId, Surfaces,
};
use rikka_picture::{Feed, ImportedBuffer, ImportedFrame, ImportedPlane, Lease};
use slotmap::SecondaryMap;

use crate::order::Order;
use crate::shared::Pixels;

static NEXT_IDENTITY: AtomicU64 = AtomicU64::new(1);

pub(super) struct Pictures {
    orders: Sender<Order>,
    shown: HashMap<SurfaceId, Pixels>,
    identities: SecondaryMap<BufferId, u64>,
    damage: SurfaceDamage,
}

enum Taken {
    Frame(ImportedFrame),
    Raster(u32, u32, Vec<u8>),
}

impl Pictures {
    pub(super) fn new(orders: Sender<Order>) -> Pictures {
        Pictures {
            orders,
            shown: HashMap::new(),
            identities: SecondaryMap::new(),
            damage: SurfaceDamage::default(),
        }
    }

    pub(super) fn of(&self, surface: SurfaceId) -> Option<&Pixels> {
        self.shown.get(&surface)
    }

    pub(super) fn forget(&mut self, surface: SurfaceId) {
        self.shown.remove(&surface);
    }

    pub(super) fn update(&mut self, surfaces: &mut Surfaces, surface: SurfaceId) {
        surfaces.take_damage_into(surface, &mut self.damage);
        let buffer = surfaces.get(surface).and_then(|state| state.buffer());
        let (Some(buffer), Some(content)) = (buffer, surfaces.content(surface)) else {
            return self.forget(surface);
        };
        let taken = match content {
            BufferContent::Dmabuf(dmabuf) => {
                let identity = self.identities.get(buffer).copied().unwrap_or_else(|| {
                    let identity = NEXT_IDENTITY.fetch_add(1, Ordering::Relaxed);
                    self.identities.insert(buffer, identity);
                    identity
                });
                imported(dmabuf, identity)
                    .map(Taken::Frame)
                    .map_err(|error| error.to_string())
            }
            BufferContent::Shm(shm) => raster(&shm),
            BufferContent::SinglePixel(colour) => Ok(Taken::Raster(1, 1, single(colour))),
        };
        match taken {
            Ok(Taken::Frame(frame)) => self.show_frame(surfaces, surface, frame),
            Ok(Taken::Raster(width, height, pixels)) => {
                surfaces.uploaded(surface);
                self.feed(surface).show(width, height, pixels);
            }
            Err(error) => tracing::warn!(error, "failed to take an embedded window's picture"),
        }
    }

    fn show_frame(
        &mut self,
        surfaces: &mut Surfaces,
        surface: SurfaceId,
        mut frame: ImportedFrame,
    ) {
        if self.damage.surface.is_empty() && !self.damage.buffer.is_empty() {
            frame.damage = Some(
                self.damage
                    .buffer
                    .iter()
                    .map(|rect| {
                        rikka_types::Rect::new(
                            rect.loc.x as f32,
                            rect.loc.y as f32,
                            rect.size.w as f32,
                            rect.size.h as f32,
                        )
                    })
                    .collect(),
            );
        }
        frame.lease = surfaces.hold(surface).map(|hold| {
            let orders = self.orders.clone();
            Lease::new().on_released(move || {
                if orders.send(Order::Released(hold)).is_err() {
                    tracing::trace!("an embedded buffer outlived its display");
                }
            })
        });
        let buffer = match self.shown.get(&surface) {
            Some(Pixels::Imported(buffer)) => buffer.clone(),
            _ => {
                let buffer = ImportedBuffer::new();
                self.shown.insert(surface, Pixels::Imported(buffer.clone()));
                buffer
            }
        };
        buffer.show(frame);
    }

    fn feed(&mut self, surface: SurfaceId) -> Feed {
        match self.shown.get(&surface) {
            Some(Pixels::Feed(feed)) => feed.clone(),
            _ => {
                let feed = Feed::new();
                self.shown.insert(surface, Pixels::Feed(feed.clone()));
                feed
            }
        }
    }
}

fn imported(dmabuf: &Dmabuf, identity: u64) -> io::Result<ImportedFrame> {
    let planes = dmabuf
        .planes()
        .iter()
        .map(|plane| {
            Ok(ImportedPlane {
                fd: plane.fd().try_clone_to_owned()?,
                offset: plane.offset(),
                stride: plane.stride(),
            })
        })
        .collect::<io::Result<Vec<ImportedPlane>>>()?;
    let (size, format) = (dmabuf.size(), dmabuf.format());
    Ok(ImportedFrame {
        buffer: identity,
        width: size.w.unsigned_abs(),
        height: size.h.unsigned_abs(),
        fourcc: format.fourcc.0,
        modifier: format.modifier.0,
        planes,
        lease: None,
        damage: None,
        pulse: None,
    })
}

fn raster(shm: &ShmBuffer<'_>) -> Result<Taken, String> {
    let size = shm.size();
    let pixels = shm
        .with_pixels(|pixels| {
            area_to_rgba(pixels, shm.format(), shm.stride(), Rect::from_size(size))
        })
        .map_err(|error| error.to_string())?
        .map_err(|error| error.to_string())?;
    Ok(Taken::Raster(
        size.w.unsigned_abs(),
        size.h.unsigned_abs(),
        pixels,
    ))
}

fn single(colour: Rgba) -> Vec<u8> {
    [colour.r, colour.g, colour.b, colour.a]
        .map(|channel| (channel >> 24) as u8)
        .to_vec()
}
