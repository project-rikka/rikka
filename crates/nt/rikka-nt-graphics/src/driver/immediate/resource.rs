use std::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, Ordering};

use rikka_nt_abi::NtStatus;
use rikka_nt_hazards::Marks;
use rikka_nt_kernel::subsystem::User;
use rikka_vulkan::vk;

use super::following::Following;
use super::storage::{Kind, Place, Storage};
use crate::driver::fields::{Address, Request, requests};
use crate::gpu::{Buffer, Device, Error, Format, Image, Shown, level_of};
use crate::kmt::structures;
use crate::shared::Backing;

pub(in crate::driver) const IS_SHARED: u32 = 0x2;

pub(in crate::driver) mod dimension {
    pub(in crate::driver) const BUFFER: u32 = 1;
    pub(in crate::driver) const LINE: u32 = 2;
    pub(in crate::driver) const PLANE: u32 = 3;
    pub(in crate::driver) const SPACE: u32 = 4;
    pub(in crate::driver) const CUBE: u32 = 5;
    pub(in crate::driver) const RAW_BUFFER: u32 = 6;
}

pub(in crate::driver) mod usage {
    pub(in crate::driver) const DYNAMIC: u32 = 2;
    pub(in crate::driver) const STAGING: u32 = 3;
}

pub(in crate::driver) mod bind {
    pub(in crate::driver) const CONSTANTS: u32 = 0x4;
    pub(in crate::driver) const STREAM_OUTPUT: u32 = 0x10;
    pub(in crate::driver) const RENDER_TARGET: u32 = 0x20;
    pub(in crate::driver) const DEPTH: u32 = 0x40;
    pub(in crate::driver) const UNORDERED: u32 = 0x100;
}

requests! {
    CreateResource {
        levels: Address,
        contents: Address,
        dimension: u32,
        usage: u32,
        bind: u32,
        map: u32,
        misc: u32,
        format: u32,
        samples: u32,
        sample_quality: u32,
        level_count: u32,
        layer_count: u32,
        primary: Address,
        stride: u32,
    }
    Subresource {
        data: Address,
        row_len: u32,
        slice_len: u32,
    }
}

structures! {
    LevelSize {
        width: u32,
        height: u32,
        depth: u32,
        physical: [u32; 3],
    }
}

#[derive(Clone, Copy, Debug)]
pub(in crate::driver) struct Contents {
    pub(in crate::driver) data: u64,
    pub(in crate::driver) row_len: u32,
    pub(in crate::driver) slice_len: u32,
}

impl From<Subresource> for Contents {
    fn from(given: Subresource) -> Self {
        Self {
            data: given.data.0,
            row_len: given.row_len,
            slice_len: given.slice_len,
        }
    }
}

#[derive(Clone, Copy, Debug)]
pub(in crate::driver) enum Memory {
    Image,
    Linear(rikka_vulkan_memory::Placement),
    Both(rikka_vulkan_memory::Placement),
    Shown,
}

pub(in crate::driver) const LONGEST_CONSTANTS: u64 = 0x1_0000;

#[derive(Clone, Copy, Debug, Default)]
pub(in crate::driver) struct Placement {
    pub(in crate::driver) offset: u64,
    pub(in crate::driver) row_len: u32,
    pub(in crate::driver) slice_len: u32,
}

#[derive(Debug)]
pub(in crate::driver) struct Texture {
    pub(in crate::driver) image: Option<Image>,
    pub(in crate::driver) format: Format,
    pub(in crate::driver) number: u32,
    pub(in crate::driver) has_alpha: bool,
    pub(in crate::driver) extent: vk::Extent3D,
    pub(in crate::driver) level_count: u32,
    pub(in crate::driver) layer_count: u32,
    pub(in crate::driver) samples: vk::SampleCountFlags,
    pub(in crate::driver) dimension: u32,
    pub(in crate::driver) is_depth: bool,
    pub(in crate::driver) linear: Option<Storage>,
    pub(in crate::driver) shown: Option<Shown>,
    pub(in crate::driver) is_packed: bool,
}

#[derive(Debug)]
pub(in crate::driver) enum Contained {
    Buffer(Storage),
    Texture(Texture),
}

#[derive(Debug)]
pub(in crate::driver) struct Resource {
    pub(in crate::driver) contained: Contained,
    pub(in crate::driver) usage: u32,
    pub(in crate::driver) len: u64,
    pub(in crate::driver) stride: u32,
    counter: Option<Buffer>,
    pub(in crate::driver) number: u32,
    pub(in crate::driver) following: Option<Following>,
    pub(super) marks: Marks,
    used: AtomicU64,
    pub(in crate::driver) posted: AtomicU64,
    pub(in crate::driver) users: AtomicU32,
    pub(super) can_be_target: AtomicBool,
}

const ALLOCATION_STEP: u32 = 0x40;
static NEXT_NUMBER: AtomicU32 = AtomicU32::new(0x8000_0000);

const BUFFER_USAGE: vk::BufferUsageFlags2 = vk::BufferUsageFlags2::TRANSFER_SRC
    .union(vk::BufferUsageFlags2::TRANSFER_DST)
    .union(vk::BufferUsageFlags2::UNIFORM_BUFFER)
    .union(vk::BufferUsageFlags2::STORAGE_BUFFER)
    .union(vk::BufferUsageFlags2::UNIFORM_TEXEL_BUFFER)
    .union(vk::BufferUsageFlags2::STORAGE_TEXEL_BUFFER)
    .union(vk::BufferUsageFlags2::VERTEX_BUFFER)
    .union(vk::BufferUsageFlags2::INDEX_BUFFER)
    .union(vk::BufferUsageFlags2::INDIRECT_BUFFER)
    .union(vk::BufferUsageFlags2::TRANSFORM_FEEDBACK_BUFFER_EXT);

impl Kind {
    fn of_buffer(device: &Device, usage: u32, has_constants: bool) -> Self {
        Self {
            usage: BUFFER_USAGE,
            location: match usage {
                usage::STAGING => rikka_vulkan_memory::Placement::Readback,
                _ if has_constants && device.gpu.reads_constants_from_afar() => {
                    rikka_vulkan_memory::Placement::Readback
                }
                usage::DYNAMIC => rikka_vulkan_memory::Placement::Upload,
                _ if has_constants => rikka_vulkan_memory::Placement::Upload,
                _ => rikka_vulkan_memory::Placement::Device,
            },
            has_constants,
        }
    }

    pub(in crate::driver) fn of_texture(location: rikka_vulkan_memory::Placement) -> Self {
        Self {
            usage: vk::BufferUsageFlags2::TRANSFER_SRC | vk::BufferUsageFlags2::TRANSFER_DST,
            location,
            has_constants: false,
        }
    }
}

impl Resource {
    fn new(contained: Contained, usage: u32, len: u64) -> Self {
        Self {
            contained,
            usage,
            len,
            stride: 0,
            counter: None,
            number: NEXT_NUMBER.fetch_add(ALLOCATION_STEP, Ordering::Relaxed),
            following: None,
            marks: Marks::default(),
            used: AtomicU64::new(0),
            posted: AtomicU64::new(0),
            users: AtomicU32::new(0),
            can_be_target: AtomicBool::new(false),
        }
    }

    pub(in crate::driver) fn create(
        device: &'static Device,
        asked: &CreateResource,
        size: LevelSize,
        is_shown: bool,
    ) -> Result<Self, Error> {
        if asked.dimension == dimension::BUFFER {
            let len = u64::from(size.width);
            let has_constants = asked.bind & bind::CONSTANTS != 0;
            let kind = Kind::of_buffer(device, asked.usage, has_constants);
            let contained = Contained::Buffer(Storage::new(device, len, kind)?);
            let counter = if asked.bind & bind::STREAM_OUTPUT != 0 {
                let usage = vk::BufferUsageFlags2::TRANSFORM_FEEDBACK_COUNTER_BUFFER_EXT
                    | vk::BufferUsageFlags2::INDIRECT_BUFFER;
                Some(Buffer::new(
                    device,
                    4,
                    usage,
                    rikka_vulkan_memory::Placement::Device,
                )?)
            } else {
                None
            };
            return Ok(Self {
                stride: asked.stride,
                counter,
                ..Self::new(contained, asked.usage, len)
            });
        }
        let texture = Texture::create(device, asked, size, is_shown)?;
        Ok(Self::of_texture(texture, asked.usage))
    }

    pub(in crate::driver) fn exported(
        device: &'static Device,
        asked: &CreateResource,
        size: LevelSize,
    ) -> Result<(Self, Backing), Error> {
        let mut texture = Texture::described(device, asked, size)?;
        let (image, backing) = Image::exported(device, &texture.describe(asked.bind))?;
        texture.image = Some(image);
        Ok((Self::of_texture(texture, asked.usage), backing))
    }

    pub(in crate::driver) fn imported(
        device: &'static Device,
        asked: &CreateResource,
        size: LevelSize,
        backing: &Backing,
    ) -> Result<Self, Error> {
        let mut texture = Texture::described(device, asked, size)?;
        let image = Image::imported(device, &texture.describe(asked.bind), backing)?;
        texture.image = Some(image);
        Ok(Self::of_texture(texture, asked.usage))
    }

    pub(in crate::driver) fn of_texture(texture: Texture, usage: u32) -> Self {
        Self::new(Contained::Texture(texture), usage, 0)
    }

    pub(in crate::driver) fn written_buffer(
        device: &'static Device,
        len: u64,
    ) -> Result<Self, Error> {
        let kind = Kind::of_buffer(device, usage::DYNAMIC, false);
        let contained = Contained::Buffer(Storage::new(device, len, kind)?);
        Ok(Self::new(contained, usage::DYNAMIC, len))
    }

    pub(in crate::driver) fn texture(&self) -> Option<&Texture> {
        match &self.contained {
            Contained::Texture(texture) => Some(texture),
            Contained::Buffer(_) => None,
        }
    }

    pub(in crate::driver) fn image(&self) -> Option<vk::Image> {
        Some(self.texture()?.image.as_ref()?.raw)
    }

    pub(in crate::driver) fn written_len(&self) -> u64 {
        self.counter.as_ref().map_or(0, |counter| counter.address)
    }

    pub(in crate::driver) fn buffer(&self) -> Option<&'static Place> {
        match &self.contained {
            Contained::Buffer(storage) => Some(storage.place()),
            Contained::Texture(_) => None,
        }
    }

    pub(in crate::driver) fn storage(&self) -> Option<&Storage> {
        match &self.contained {
            Contained::Buffer(storage) => Some(storage),
            Contained::Texture(texture) => texture.linear.as_ref(),
        }
    }

    pub(in crate::driver) fn follow_use(&self, work: u64) {
        if self.usage == usage::STAGING {
            self.posted.store(work, Ordering::Relaxed);
        }
    }

    pub(in crate::driver) fn last_use(&self) -> u64 {
        self.used.load(Ordering::Relaxed)
    }

    pub(in crate::driver) fn use_in(&self, submission: u64) {
        if self.used.load(Ordering::Relaxed) != submission {
            self.used.store(submission, Ordering::Relaxed);
        }
    }

    pub(in crate::driver) fn destroy(self, device: &Device) {
        if let Some(counter) = self.counter {
            counter.destroy(device);
        }
        if let Some(following) = self.following {
            following.destroy(device);
        }
        match self.contained {
            Contained::Buffer(storage) => storage.destroy(device),
            Contained::Texture(texture) => {
                if let Some(image) = texture.image {
                    image.destroy(device);
                }
                if let Some(linear) = texture.linear {
                    linear.destroy(device);
                }
            }
        }
    }
}

impl Texture {
    fn create(
        device: &'static Device,
        asked: &CreateResource,
        size: LevelSize,
        is_shown: bool,
    ) -> Result<Self, Error> {
        let texture = Self::described(device, asked, size)?;
        let memory = match asked.usage {
            usage::STAGING => Memory::Linear(rikka_vulkan_memory::Placement::Readback),
            usage::DYNAMIC => Memory::Both(rikka_vulkan_memory::Placement::Upload),
            _ if is_shown && texture.can_be_shown() => Memory::Shown,
            _ => Memory::Image,
        };
        texture.with_memory(device, asked.bind, memory)
    }

    fn described(device: &Device, asked: &CreateResource, size: LevelSize) -> Result<Self, Error> {
        let is_depth = asked.bind & bind::DEPTH != 0 || Format::is_depth_only(asked.format);
        let format = if is_depth {
            device.gpu.depth_format(asked.format)
        } else {
            Format::color(asked.format)
        };
        let format = format.ok_or(Error::Call(vk::Result::ERROR_FORMAT_NOT_SUPPORTED))?;
        let is_space = asked.dimension == dimension::SPACE;
        let extent = vk::Extent3D {
            width: format.stored_width(size.width),
            height: size.height.max(1),
            depth: if is_space { size.depth.max(1) } else { 1 },
        };
        Ok(Self {
            image: None,
            format,
            number: asked.format,
            has_alpha: Format::has_alpha(asked.format),
            extent,
            level_count: asked.level_count.max(1),
            layer_count: asked.layer_count.max(1),
            samples: vk::SampleCountFlags::from_raw(asked.samples.max(1)),
            dimension: asked.dimension,
            is_depth,
            linear: None,
            shown: None,
            is_packed: false,
        })
    }

    pub(in crate::driver) fn with_memory(
        mut self,
        device: &'static Device,
        bound: u32,
        memory: Memory,
    ) -> Result<Self, Error> {
        if matches!(memory, Memory::Shown) {
            let (image, shown) = Image::shown(device, self.describe(bound))?;
            self.image = Some(image);
            self.shown = Some(shown);
        } else if !matches!(memory, Memory::Linear(_)) {
            self.image = Some(Image::new(device, &self.describe(bound))?);
        }
        if let Memory::Linear(location) | Memory::Both(location) = memory {
            let kind = Kind::of_texture(location);
            self.linear = Some(Storage::new(device, self.linear_len(), kind)?);
        }
        Ok(self)
    }

    fn can_be_shown(&self) -> bool {
        self.dimension == dimension::PLANE
            && !self.is_depth
            && self.level_count == 1
            && self.layer_count == 1
            && self.samples == vk::SampleCountFlags::TYPE_1
    }

    pub(in crate::driver) fn takes_resolved(&self) -> bool {
        self.dimension == dimension::PLANE
            && self.level_count == 1
            && self.samples == vk::SampleCountFlags::TYPE_1
            && Format::can_be_curved(self.number)
    }

    fn describe(&self, bound: u32) -> vk::ImageCreateInfo<'static> {
        let mut usage = vk::ImageUsageFlags::TRANSFER_SRC
            | vk::ImageUsageFlags::TRANSFER_DST
            | vk::ImageUsageFlags::SAMPLED;
        if self.is_depth {
            usage |= vk::ImageUsageFlags::DEPTH_STENCIL_ATTACHMENT;
        } else if bound & bind::RENDER_TARGET != 0 || self.takes_resolved() {
            usage |= vk::ImageUsageFlags::COLOR_ATTACHMENT;
        }
        if bound & bind::UNORDERED != 0 {
            usage |= vk::ImageUsageFlags::STORAGE;
        }
        let mut flags = vk::ImageCreateFlags::empty();
        if !self.is_depth {
            flags |= vk::ImageCreateFlags::MUTABLE_FORMAT | vk::ImageCreateFlags::EXTENDED_USAGE;
        }
        let is_square = self.extent.width == self.extent.height;
        let kind = match self.dimension {
            dimension::LINE => vk::ImageType::TYPE_1D,
            dimension::SPACE => {
                if bound & (bind::RENDER_TARGET | bind::UNORDERED) != 0 {
                    flags |= vk::ImageCreateFlags::TYPE_2D_ARRAY_COMPATIBLE;
                }
                vk::ImageType::TYPE_3D
            }
            _ => {
                if self.layer_count >= 6
                    && is_square
                    && self.samples == vk::SampleCountFlags::TYPE_1
                {
                    flags |= vk::ImageCreateFlags::CUBE_COMPATIBLE;
                }
                vk::ImageType::TYPE_2D
            }
        };
        vk::ImageCreateInfo::default()
            .flags(flags)
            .image_type(kind)
            .format(self.format.raw)
            .extent(self.extent)
            .mip_levels(self.level_count)
            .array_layers(self.layer_count)
            .samples(self.samples)
            .tiling(vk::ImageTiling::OPTIMAL)
            .usage(usage)
    }

    pub(in crate::driver) fn level_extent(&self, level: u32) -> vk::Extent3D {
        level_of(self.extent, level)
    }

    pub(in crate::driver) fn place(&self, subresource: u32) -> (u32, u32) {
        (
            subresource % self.level_count,
            subresource / self.level_count,
        )
    }

    pub(in crate::driver) fn layers(&self, subresource: u32) -> vk::ImageSubresourceLayers {
        let (level, layer) = self.place(subresource);
        vk::ImageSubresourceLayers::default()
            .aspect_mask(self.format.aspects())
            .mip_level(level)
            .base_array_layer(layer)
            .layer_count(1)
    }

    fn subresource_len(&self, level: u32) -> Placement {
        const ROW_ALIGNMENT: u32 = 256;
        let extent = self.level_extent(level);
        let (row_len, rows) = self.format.rows(extent.width, extent.height);
        let row_len = if self.is_packed {
            row_len
        } else {
            row_len.next_multiple_of(ROW_ALIGNMENT)
        };
        Placement {
            offset: 0,
            row_len,
            slice_len: row_len * rows,
        }
    }

    pub(in crate::driver) fn placement(&self, subresource: u32) -> Placement {
        let (level, layer) = self.place(subresource);
        let len_of = |level: u32| {
            u64::from(self.subresource_len(level).slice_len)
                * u64::from(self.level_extent(level).depth)
        };
        let layer_len: u64 = (0..self.level_count).map(len_of).sum();
        let before: u64 = (0..level).map(len_of).sum();
        Placement {
            offset: layer_len * u64::from(layer) + before,
            ..self.subresource_len(level)
        }
    }

    pub(in crate::driver) fn linear_len(&self) -> u64 {
        self.placement(self.level_count * self.layer_count).offset
    }

    pub(in crate::driver) fn whole(&self) -> vk::ImageSubresourceRange {
        vk::ImageSubresourceRange::default()
            .aspect_mask(self.format.aspects())
            .level_count(vk::REMAINING_MIP_LEVELS)
            .layer_count(vk::REMAINING_ARRAY_LAYERS)
    }
}

pub(in crate::driver) fn read_request(
    request: Request<CreateResource>,
) -> Result<(CreateResource, LevelSize), NtStatus> {
    let asked = request.read()?;
    Ok((asked, User::new(asked.levels.0).read()?))
}
