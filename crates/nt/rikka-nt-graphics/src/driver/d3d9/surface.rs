use std::sync::OnceLock;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};

use rikka_nt_abi::NtStatus;
use rikka_nt_shader::legacy::Shape as Seen;
use rikka_sync::Mutex;
use rikka_vulkan::vk;
use rikka_vulkan_memory::Placement;

use super::formats::{LegacyFormat, number, samples};
use crate::driver::fields::Fields;
use crate::driver::immediate::context::Garbage;
use crate::driver::immediate::resource::{Contents, Memory, Resource, Texture, bind, dimension};
use crate::driver::immediate::storage::{Kind, Storage};
use crate::driver::immediate::view::{ShaderView, Shape, TargetView};
use crate::gpu::{Device, Error, Format, level_of};
use crate::swapchain::screen;
use crate::video::Side;

mod flag {
    pub(super) const TARGET: u32 = 1 << 0;
    pub(super) const DEPTH: u32 = 1 << 1;
    pub(super) const MAKES_LEVELS: u32 = 1 << 4;
    pub(super) const TEXTURE: u32 = 1 << 16;
    pub(super) const CUBE: u32 = 1 << 17;
    pub(super) const VOLUME: u32 = 1 << 18;
    pub(super) const VERTICES: u32 = 1 << 19;
    pub(super) const INDICES: u32 = 1 << 20;
}

#[derive(Clone, Copy, Debug)]
pub(super) struct Part {
    width: u32,
    height: u32,
    depth: u32,
    pub(super) memory: Contents,
}

#[derive(Debug)]
pub(super) struct Request {
    format: u32,
    pool: u32,
    sample_kind: u32,
    sample_quality: u32,
    level_count: u32,
    flags: u32,
    parts: Vec<Part>,
    pub(super) handle: u64,
}

impl Request {
    pub(super) fn read(request: u64) -> Result<Self, NtStatus> {
        const MOST_PARTS: u32 = 1 << 16;
        let mut asked = Fields::new(request);
        let [format, pool, sample_kind, sample_quality] = asked.words()?;
        let list = asked.pointer()?;
        let [part_count, level_count, _, _, _, _] = asked.words()?;
        let handle = asked.skip_pointer();
        let flags = asked.word()?;
        if part_count == 0 || part_count > MOST_PARTS {
            return Err(NtStatus::INVALID_PARAMETER);
        }
        let mut list = Fields::new(list);
        let parts = (0..part_count)
            .map(|_| {
                let [width, height, depth] = list.words()?;
                let data = list.pointer()?;
                let [row_len, slice_len] = list.words()?;
                list.finish();
                Ok(Part {
                    width,
                    height,
                    depth,
                    memory: Contents {
                        data,
                        row_len,
                        slice_len,
                    },
                })
            })
            .collect::<Result<_, NtStatus>>()?;
        Ok(Self {
            format,
            pool,
            sample_kind,
            sample_quality,
            level_count: level_count.max(1),
            flags,
            parts,
            handle,
        })
    }

    pub(super) fn read_open(request: u64) -> Result<Self, NtStatus> {
        const X8R8G8B8: u32 = 22;
        const LOCAL_VIDEO_MEMORY: u32 = 3;
        const IS_TARGET: u32 = 1;
        const IS_PRIMARY: u32 = 0x8000;
        let mut asked = Fields::new(request);
        asked.word()?;
        asked.pointer()?;
        asked.word()?;
        asked.pointer()?;
        asked.word()?;
        let handle = asked.skip_pointer();
        let mode = screen().ok_or(NtStatus::NOT_FOUND)?.mode();
        Ok(Self {
            format: X8R8G8B8,
            pool: LOCAL_VIDEO_MEMORY,
            sample_kind: 0,
            sample_quality: 0,
            level_count: 1,
            flags: IS_TARGET | IS_PRIMARY,
            parts: vec![Part {
                width: mode.width,
                height: mode.height,
                depth: 0,
                memory: Contents {
                    data: 0,
                    row_len: 0,
                    slice_len: 0,
                },
            }],
            handle,
        })
    }

    fn has(&self, flag: u32) -> bool {
        self.flags & flag != 0
    }
}

type Views = [OnceLock<Option<Box<ShaderView>>>; 2];

type Targets = Mutex<Vec<((u32, bool), Box<TargetView>)>>;

type Pictures = Mutex<Vec<(u32, Box<Side>)>>;

#[derive(Debug)]
pub(super) struct Surface {
    pub(super) format: Option<&'static LegacyFormat>,
    pub(super) resource: Option<&'static Resource>,
    pub(super) kind: Seen,
    pub(super) memory: Option<Vec<Part>>,
    pub(super) extent: vk::Extent3D,
    level_count: u32,
    views: Views,
    targets: Targets,
    pictures: Pictures,
    linear: OnceLock<Option<Storage>>,
    is_target: bool,
    is_ahead: AtomicBool,
    pub(super) uploaded: AtomicU64,
    pub(super) read: AtomicU64,
}

const SYSTEM_MEMORY: u32 = 1;

impl Surface {
    pub(super) fn new(device: &'static Device, asked: &Request) -> Result<Self, Error> {
        let first = asked.parts[0];
        let format = LegacyFormat::find(asked.format);
        let kind = if asked.has(flag::CUBE) {
            Seen::Cube
        } else if asked.has(flag::VOLUME) {
            Seen::Space
        } else {
            Seen::Plane
        };
        let mut surface = Self {
            format,
            resource: None,
            kind,
            memory: None,
            extent: vk::Extent3D {
                width: first.width,
                height: first.height.max(1),
                depth: first.depth.max(1),
            },
            level_count: asked.level_count,
            views: Views::default(),
            targets: Targets::default(),
            pictures: Pictures::default(),
            linear: OnceLock::new(),
            is_target: asked.has(flag::TARGET | flag::DEPTH),
            is_ahead: AtomicBool::new(asked.has(flag::TARGET | flag::DEPTH)),
            uploaded: AtomicU64::new(0),
            read: AtomicU64::new(0),
        };
        if asked.pool == SYSTEM_MEMORY {
            let mut parts = asked.parts.clone();
            if let Some(format) = format.filter(|format| format.is_disguised()) {
                for part in &mut parts {
                    let (row_len, row_count) = format.plain.rows(part.width, part.height);
                    part.memory.row_len = row_len;
                    part.memory.slice_len = row_len * row_count;
                }
            }
            surface.memory = Some(parts);
            return Ok(surface);
        }
        let is_buffer = asked.has(flag::VERTICES | flag::INDICES)
            || asked.format == number::VERTICES
            || number::DATA.contains(&asked.format);
        let resource = if is_buffer {
            Resource::written_buffer(device, first.width.into())?
        } else {
            let unknown = Error::Call(vk::Result::ERROR_FORMAT_NOT_SUPPORTED);
            let format = format.ok_or(unknown)?;
            if format.is_nothing() {
                return Ok(surface);
            }
            surface.image(device, asked, format)?
        };
        surface.resource = Some(Box::leak(Box::new(resource)));
        Ok(surface)
    }

    fn image(
        &self,
        device: &'static Device,
        asked: &Request,
        format: &LegacyFormat,
    ) -> Result<Resource, Error> {
        let is_space = self.kind == Seen::Space;
        let whole_chain = |extent: vk::Extent3D| {
            let longest = extent.width.max(extent.height).max(extent.depth);
            u32::BITS - longest.leading_zeros()
        };
        let layer_count = (asked.parts.len() as u32).div_ceil(asked.level_count);
        let samples = samples(asked.sample_kind, asked.sample_quality);
        let texture = Texture {
            image: None,
            format: format.plain,
            number: 0,
            has_alpha: format.has_alpha(),
            extent: vk::Extent3D {
                width: format.plain.stored_width(self.extent.width),
                ..self.extent
            },
            level_count: if asked.has(flag::MAKES_LEVELS) {
                whole_chain(self.extent)
            } else {
                asked.level_count
            },
            layer_count: if is_space { 1 } else { layer_count },
            samples: vk::SampleCountFlags::from_raw(samples),
            dimension: if is_space {
                dimension::SPACE
            } else {
                dimension::PLANE
            },
            is_depth: format.is_depth(),
            linear: None,
            shown: None,
            is_packed: format.is_disguised(),
        };
        let can_be_drawn_to = asked.has(flag::TARGET) || !asked.has(flag::TEXTURE);
        let has_blocks = format.plain.block > 1;
        let bound = if can_be_drawn_to && !has_blocks && !format.is_depth() {
            bind::RENDER_TARGET
        } else {
            0
        };
        let texture = texture.with_memory(device, bound, Memory::Image)?;
        Ok(Resource::of_texture(texture, 0))
    }

    pub(super) fn texture(&self) -> Option<&'static Texture> {
        self.resource?.texture()
    }

    pub(super) fn subresource(&self, asked: u32) -> u32 {
        let Some(texture) = self.texture() else {
            return asked;
        };
        let (level, layer) = (asked % self.level_count, asked / self.level_count);
        layer * texture.level_count + level
    }

    pub(super) fn is_program_buffer(&self) -> bool {
        self.memory.is_some() && self.format.is_none()
    }

    pub(super) fn program_memory(&self) -> Option<u64> {
        Some(self.memory.as_ref()?.first()?.memory.data)
    }

    pub(super) fn level_count(&self) -> u32 {
        self.level_count
    }

    pub(super) fn level_extent(&self, level: u32) -> vk::Extent3D {
        level_of(self.extent, level)
    }

    pub(super) fn plain_format(&self) -> Option<Format> {
        Some(self.format?.plain)
    }

    pub(super) fn linear(&'static self, device: &'static Device) -> Option<&'static Storage> {
        let make = || {
            let texture = self.texture()?;
            let kind = Kind::of_texture(Placement::Readback);
            Storage::new(device, texture.linear_len(), kind)
                .inspect_err(|error| tracing::error!("failed to make linear memory: {error}"))
                .ok()
        };
        self.linear.get_or_init(make).as_ref()
    }

    pub(super) fn change(&self) {
        self.is_ahead.store(true, Ordering::Relaxed);
    }

    pub(super) fn is_ahead(&self) -> bool {
        self.is_ahead.load(Ordering::Relaxed)
    }

    pub(super) fn catch_up(&self) {
        self.is_ahead.store(self.is_target, Ordering::Relaxed);
    }

    pub(super) fn view(&self, device: &Device, is_srgb: bool) -> Option<&'static ShaderView> {
        let (resource, format) = (self.resource?, self.format?);
        let is_srgb = is_srgb && format.srgb.is_some();
        let make = || {
            let texture = resource.texture()?;
            let shape = Shape {
                kind: match self.kind {
                    Seen::Plane => vk::ImageViewType::TYPE_2D,
                    Seen::Cube => vk::ImageViewType::CUBE,
                    Seen::Space => vk::ImageViewType::TYPE_3D,
                },
                level: 0,
                levels: texture.level_count,
                layer: 0,
                layers: if self.kind == Seen::Cube { 6 } else { 1 },
            };
            let aspects = if format.is_depth() {
                vk::ImageAspectFlags::DEPTH
            } else {
                vk::ImageAspectFlags::COLOR
            };
            let seen = (format.seen(is_srgb), aspects);
            ShaderView::over_image(device, resource, &shape, seen, format.components())
                .inspect_err(|error| tracing::error!("failed to view texture: {error}"))
                .ok()
                .map(Box::new)
        };
        let view = self.views[usize::from(is_srgb)].get_or_init(make);
        let view = view.as_deref()?;
        Some(unsafe { &*std::ptr::from_ref(view) })
    }

    pub(super) fn blank(device: &'static Device, kind: Seen) -> Result<Self, Error> {
        const NOTHING: Part = Part {
            width: 1,
            height: 1,
            depth: 1,
            memory: Contents {
                data: 0,
                row_len: 0,
                slice_len: 0,
            },
        };
        const VIDEO_MEMORY: u32 = 2;
        let (flags, count) = match kind {
            Seen::Plane => (0, 1),
            Seen::Cube => (flag::CUBE, 6),
            Seen::Space => (flag::VOLUME, 1),
        };
        let asked = Request {
            format: number::BLANK,
            pool: VIDEO_MEMORY,
            sample_kind: 0,
            sample_quality: 0,
            level_count: 1,
            flags: flags | flag::TEXTURE,
            parts: vec![NOTHING; count],
            handle: 0,
        };
        Self::new(device, &asked)
    }

    pub(super) fn target(
        &self,
        device: &Device,
        part: u32,
        is_srgb: bool,
    ) -> Option<&'static TargetView> {
        let (resource, format) = (self.resource?, self.format?);
        let is_srgb = is_srgb && format.srgb.is_some();
        let key = (part, is_srgb);
        let mut targets = self.targets.lock();
        let known = targets.iter().position(|(known, _)| *known == key);
        let index = if let Some(index) = known {
            index
        } else {
            let texture = resource.texture()?;
            let (level, layer) = texture.place(self.subresource(part));
            let shape = Shape {
                kind: vk::ImageViewType::TYPE_2D_ARRAY,
                level,
                levels: 1,
                layer,
                layers: 1,
            };
            let seen = Format {
                raw: format.seen(is_srgb),
                ..format.plain
            };
            let made = TargetView::of_part(device, resource, seen, shape)
                .inspect_err(|error| tracing::error!("failed to view target: {error}"))
                .ok()?;
            targets.push((key, Box::new(made)));
            targets.len() - 1
        };
        Some(unsafe { &*std::ptr::from_ref(&*targets[index].1) })
    }

    pub(super) fn picture(
        &self,
        part: u32,
        make: impl FnOnce() -> Option<Side>,
    ) -> Option<&'static Side> {
        let mut pictures = self.pictures.lock();
        let known = pictures.iter().position(|(known, _)| *known == part);
        let index = if let Some(index) = known {
            index
        } else {
            pictures.push((part, Box::new(make()?)));
            pictures.len() - 1
        };
        Some(unsafe { &*std::ptr::from_ref(&*pictures[index].1) })
    }

    pub(super) fn into_garbage(self) -> Vec<Garbage> {
        let mut garbage = Vec::new();
        for view in self.views {
            garbage.extend(view.into_inner().flatten().map(Garbage::ShaderView));
        }
        for (_, view) in self.targets.into_inner() {
            garbage.push(Garbage::TargetView(view));
        }
        for (_, view) in self.pictures.into_inner() {
            garbage.push(Garbage::Picture(view));
        }
        if let Some(storage) = self.linear.into_inner().flatten() {
            garbage.push(Garbage::Storage(Box::new(storage)));
        }
        if let Some(resource) = self.resource {
            let resource = unsafe { Box::from_raw(std::ptr::from_ref(resource).cast_mut()) };
            garbage.push(Garbage::Resource(resource));
        }
        garbage
    }
}
