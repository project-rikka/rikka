use std::ptr;
use std::sync::Arc;
use std::time::Instant;

use ash::vk;
use rikka_gpu::VideoFormat;

use crate::capabilities::Capabilities;
use crate::device::VideoDevice;
use crate::error::{Error, Result};
use crate::picture::{Image, ImageRequest};
use crate::profile::Profile;

const SPARE_BITSTREAM: u64 = 1 << 20;
const STATUS_COMPLETE: i32 = 1;
const STATUS_OVERFLOW: i32 = -1_000_299_000;

#[derive(Clone, Copy, Debug)]
pub(crate) struct Flight {
    pub(crate) ticket: u64,
    pub(crate) frame: u32,
    pub(crate) reference: u32,
    pub(crate) intra: bool,
    pub(crate) qp: Option<u8>,
    pub(crate) started: Instant,
}

pub(crate) struct Slot {
    device: Arc<VideoDevice>,
    pub(crate) input: Image,
    pub(crate) command: vk::CommandBuffer,
    pub(crate) fence: vk::Fence,
    pub(crate) query: u32,
    pub(crate) flight: Option<Flight>,
    pub(crate) bitstream: vk::Buffer,
    pub(crate) bitstream_size: u64,
    memory: vk::DeviceMemory,
    mapped: *const u8,
    coherent: bool,
}

pub(crate) struct SlotRequest<'a> {
    pub(crate) profile: &'a Profile,
    pub(crate) capabilities: &'a Capabilities,
    pub(crate) format: VideoFormat,
    pub(crate) coded: vk::Extent2D,
    pub(crate) command: vk::CommandBuffer,
    pub(crate) query: u32,
}

impl Slot {
    pub(crate) fn new(device: &Arc<VideoDevice>, request: &SlotRequest<'_>) -> Result<Slot> {
        let input = Image::new(
            device,
            &ImageRequest {
                profile: request.profile,
                format: request.capabilities.picture_format,
                extent: request.coded,
                layers: 1,
                usage: vk::ImageUsageFlags::VIDEO_ENCODE_SRC_KHR | vk::ImageUsageFlags::STORAGE,
                view_usage: vk::ImageUsageFlags::VIDEO_ENCODE_SRC_KHR,
                flags: vk::ImageCreateFlags::MUTABLE_FORMAT | vk::ImageCreateFlags::EXTENDED_USAGE,
                shared: true,
            },
        )?;
        let largest = request
            .format
            .samples(request.coded.width, request.coded.height);
        let mut slot = Slot {
            device: Arc::clone(device),
            input,
            command: request.command,
            fence: vk::Fence::null(),
            query: request.query,
            flight: None,
            bitstream: vk::Buffer::null(),
            bitstream_size: (largest + SPARE_BITSTREAM)
                .next_multiple_of(request.capabilities.size_alignment),
            memory: vk::DeviceMemory::null(),
            mapped: ptr::null(),
            coherent: true,
        };
        slot.create(request.profile)?;
        Ok(slot)
    }

    fn create(&mut self, profile: &Profile) -> Result<()> {
        let device = &self.device.device;
        self.fence = unsafe { device.create_fence(&vk::FenceCreateInfo::default(), None) }?;
        let mut buffer = vk::BufferCreateInfo::default()
            .size(self.bitstream_size)
            .usage(vk::BufferUsageFlags::VIDEO_ENCODE_DST_KHR)
            .sharing_mode(vk::SharingMode::EXCLUSIVE);
        buffer.p_next = ptr::from_ref(profile.list()).cast();
        self.bitstream = unsafe { device.create_buffer(&buffer, None) }?;
        let requirements = unsafe { device.get_buffer_memory_requirements(self.bitstream) };
        let cached = vk::MemoryPropertyFlags::HOST_VISIBLE | vk::MemoryPropertyFlags::HOST_CACHED;
        let coherent =
            vk::MemoryPropertyFlags::HOST_VISIBLE | vk::MemoryPropertyFlags::HOST_COHERENT;
        let index = self
            .device
            .memory_type(requirements.memory_type_bits, cached, coherent)?;
        self.coherent = self.device.memory.memory_types[index as usize]
            .property_flags
            .contains(vk::MemoryPropertyFlags::HOST_COHERENT);
        self.memory = self.device.allocate(requirements, cached, coherent)?;
        unsafe { device.bind_buffer_memory(self.bitstream, self.memory, 0) }?;
        self.mapped = unsafe {
            device.map_memory(self.memory, 0, vk::WHOLE_SIZE, vk::MemoryMapFlags::empty())
        }?
        .cast();
        Ok(())
    }

    pub(crate) fn wait(&self) -> Result<()> {
        let device = &self.device.device;
        unsafe {
            device.wait_for_fences(&[self.fence], true, u64::MAX)?;
            device.reset_fences(&[self.fence])?;
        }
        Ok(())
    }

    pub(crate) fn written(&self, queries: vk::QueryPool) -> Result<&[u8]> {
        let mut results = [[0_u32; 3]; 1];
        unsafe {
            self.device.device.get_query_pool_results(
                queries,
                self.query,
                &mut results,
                vk::QueryResultFlags::WAIT | vk::QueryResultFlags::WITH_STATUS_KHR,
            )
        }?;
        let [offset, written, status] = results[0];
        match status as i32 {
            STATUS_COMPLETE => {}
            STATUS_OVERFLOW => return Err(Error::Overflow(self.bitstream_size)),
            other => return Err(Error::Status(other)),
        }
        let end = u64::from(offset) + u64::from(written);
        if end > self.bitstream_size {
            return Err(Error::Overflow(self.bitstream_size));
        }
        if !self.coherent {
            let range = vk::MappedMemoryRange::default()
                .memory(self.memory)
                .offset(0)
                .size(vk::WHOLE_SIZE);
            unsafe { self.device.device.invalidate_mapped_memory_ranges(&[range]) }?;
        }
        Ok(unsafe {
            std::slice::from_raw_parts(self.mapped.add(offset as usize), written as usize)
        })
    }
}

impl Drop for Slot {
    fn drop(&mut self) {
        let device = &self.device.device;
        unsafe {
            if !self.mapped.is_null() {
                device.unmap_memory(self.memory);
            }
            device.destroy_buffer(self.bitstream, None);
            device.free_memory(self.memory, None);
            device.destroy_fence(self.fence, None);
        }
    }
}
