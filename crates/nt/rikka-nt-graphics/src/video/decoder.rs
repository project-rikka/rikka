use std::collections::VecDeque;
use std::sync::Arc;

use rikka_nt_video::{Bitstream, Info, Picture, Profile};
use rikka_vulkan::vk;

use super::codec::Codec;
use super::copy::{Decoded, Reading, Release};
use super::engine::{Engine, Limits};
use super::session::{Session, with_picture};
use crate::gpu::{Buffer, Device, Error, noting_loss, volume_of};

const OUTPUTS: u32 = 6;

#[derive(Debug)]
struct Pictures {
    image: vk::Image,
    memory: vk::DeviceMemory,
    views: Vec<vk::ImageView>,
}

#[derive(Clone, Debug, Default)]
pub(crate) struct Names {
    pub(crate) own: u64,
    pub(crate) others: Vec<u64>,
}

#[derive(Clone, Copy, Debug)]
pub(super) struct Kept {
    name: u64,
    pub(super) info: Info,
    pub(super) size: [u32; 2],
}

#[derive(Debug)]
struct Flight {
    pool: vk::CommandPool,
    commands: vk::CommandBuffer,
    bitstream: Option<Buffer>,
    parameters: vk::VideoSessionParametersKHR,
    done: u64,
}

#[derive(Debug)]
pub(crate) struct Decoder {
    device: &'static Device,
    codec: Codec,
    limits: Limits,
    extent: vk::Extent2D,
    session: Session,
    is_fresh: bool,
    references: Pictures,
    readers: Vec<Arc<Release>>,
    slots: Vec<Option<Kept>>,
    names: Option<Names>,
    outputs: Option<Pictures>,
    releases: [Option<Arc<Release>>; OUTPUTS as usize],
    next_output: usize,
    flights: VecDeque<Flight>,
}

impl Pictures {
    fn new(
        device: &Device,
        engine: &Engine,
        codec: Codec,
        extent: vk::Extent2D,
        layers: u32,
        usage: vk::ImageUsageFlags,
    ) -> Result<Self, Error> {
        let raw = &device.raw;
        let image = codec.with_profile(|profile| {
            let profiles = [*profile];
            let mut list = vk::VideoProfileListInfoKHR::default().profiles(&profiles);
            let information = vk::ImageCreateInfo::default()
                .image_type(vk::ImageType::TYPE_2D)
                .format(codec.format())
                .extent(volume_of(extent))
                .mip_levels(1)
                .array_layers(layers)
                .samples(vk::SampleCountFlags::TYPE_1)
                .tiling(vk::ImageTiling::OPTIMAL)
                .usage(usage)
                .sharing_mode(vk::SharingMode::CONCURRENT)
                .queue_family_indices(&engine.families)
                .push_next(&mut list);
            unsafe { raw.create_image(&information) }
        })?;
        let requirements = unsafe { raw.get_image_memory_requirements(image) };
        let mut made = Self {
            image,
            memory: vk::DeviceMemory::null(),
            views: Vec::new(),
        };
        let kind = device
            .gpu
            .memory
            .find_type(
                requirements.memory_type_bits,
                vk::MemoryPropertyFlags::DEVICE_LOCAL,
            )
            .ok_or(Error::Call(vk::Result::ERROR_OUT_OF_DEVICE_MEMORY));
        let fill = |made: &mut Self| -> Result<(), Error> {
            let information = vk::MemoryAllocateInfo::default()
                .allocation_size(requirements.size)
                .memory_type_index(kind?);
            made.memory = unsafe { raw.allocate_memory(&information)? };
            unsafe { raw.bind_image_memory(image, made.memory, 0)? };
            for layer in 0..layers {
                let information = vk::ImageViewCreateInfo::default()
                    .image(image)
                    .view_type(vk::ImageViewType::TYPE_2D)
                    .format(codec.format())
                    .subresource_range(range(layer));
                made.views
                    .push(unsafe { raw.create_image_view(&information)? });
            }
            Ok(())
        };
        match fill(&mut made) {
            Ok(()) => Ok(made),
            Err(error) => {
                made.destroy(device);
                Err(error)
            }
        }
    }

    fn destroy(&self, device: &Device) {
        unsafe {
            for view in &self.views {
                device.raw.destroy_image_view(*view);
            }
            device.raw.destroy_image(self.image);
            device.raw.free_memory(self.memory);
        }
    }
}

fn range(layer: u32) -> vk::ImageSubresourceRange {
    vk::ImageSubresourceRange::default()
        .aspect_mask(vk::ImageAspectFlags::COLOR)
        .level_count(1)
        .base_array_layer(layer)
        .layer_count(1)
}

fn rounded(side: u32, step: u32) -> u32 {
    side.next_multiple_of(step.max(1))
}

impl Decoder {
    pub(crate) fn new(
        device: &'static Device,
        profile: Profile,
        is_deep: bool,
        [width, height]: [u32; 2],
    ) -> Result<Self, Error> {
        const LARGEST_BLOCK: u32 = 64;
        const UNKNOWN: Error = Error::Call(vk::Result::ERROR_FEATURE_NOT_PRESENT);
        let engine = device.video.as_ref().ok_or(UNKNOWN)?;
        let limits = engine.limits(device.gpu, profile, is_deep).ok_or(UNKNOWN)?;
        let codec = Codec::new(profile, is_deep);
        let side = |side: u32, step: u32, most: u32| {
            rounded(rounded(side, LARGEST_BLOCK.min(16)), step).min(most)
        };
        let extent = vk::Extent2D {
            width: side(width, limits.step.width, limits.most.width),
            height: side(height, limits.step.height, limits.most.height),
        };
        let slots = limits.slots.min(17);
        let session = Session::new(device, engine, codec, &limits, extent, slots)?;
        use vk::ImageUsageFlags as Usage;
        let usage = if limits.is_distinct {
            Usage::VIDEO_DECODE_DPB_KHR
        } else {
            Usage::VIDEO_DECODE_DPB_KHR | Usage::VIDEO_DECODE_DST_KHR | Usage::TRANSFER_SRC
        };
        let references = Pictures::new(device, engine, codec, extent, slots, usage)
            .inspect_err(|_| session.destroy(device))?;
        Ok(Self {
            device,
            codec,
            limits,
            extent,
            session,
            is_fresh: true,
            references,
            readers: Vec::new(),
            slots: vec![None; slots as usize],
            names: None,
            outputs: None,
            releases: Default::default(),
            next_output: 0,
            flights: VecDeque::new(),
        })
    }

    pub(crate) fn rename(&mut self, names: Option<Names>) {
        self.names = names;
    }

    fn name(&self, surface: u8) -> u64 {
        const NOBODY: u64 = u64::MAX;
        match &self.names {
            Some(names) => { names.others.get(usize::from(surface)) }.map_or(NOBODY, |name| *name),
            None => surface.into(),
        }
    }

    fn own_name(&self, picture: &Picture) -> u64 {
        let own = |names: &Names| names.own;
        { self.names.as_ref() }.map_or_else(|| self.name(picture.surface), own)
    }

    pub(crate) fn known(&self, surface: u8) -> Option<Info> {
        let name = self.name(surface);
        let kept = self.slots.iter().flatten();
        { kept }
            .find(|kept| kept.name == name)
            .map(|kept| kept.info)
    }

    fn slot_of(&self, name: u64) -> Option<usize> {
        self.slots
            .iter()
            .position(|kept| kept.is_some_and(|kept| kept.name == name))
    }

    fn choose_slot(&mut self, picture: &Picture, is_second_field: bool) -> Result<usize, Error> {
        let known = self.slot_of(self.own_name(picture));
        if let (Some(slot), true) = (known, is_second_field) {
            return Ok(slot);
        }
        let references = picture.references.iter();
        let wanted: Vec<u64> = references
            .map(|reference| self.name(reference.surface))
            .collect();
        for slot in &mut self.slots {
            let is_wanted = slot.is_some_and(|kept| wanted.contains(&kept.name));
            if !is_wanted {
                *slot = None;
            }
        }
        self.slots
            .iter()
            .position(Option::is_none)
            .ok_or(Error::Call(vk::Result::ERROR_TOO_MANY_OBJECTS))
    }

    fn choose_output(&mut self, engine: &Engine, is_second_field: bool) -> Result<usize, Error> {
        use vk::ImageUsageFlags as Usage;
        if self.outputs.is_none() {
            let mut usage = Usage::VIDEO_DECODE_DST_KHR | Usage::TRANSFER_SRC;
            if !self.limits.is_distinct {
                usage |= Usage::VIDEO_DECODE_DPB_KHR;
            }
            let (codec, extent) = (self.codec, self.extent);
            let made = Pictures::new(self.device, engine, codec, extent, OUTPUTS, usage)?;
            self.outputs = Some(made);
        }
        let count = self.releases.len();
        if is_second_field {
            return Ok((self.next_output + count - 1) % count);
        }
        let output = self.next_output;
        self.next_output = (output + 1) % count;
        Ok(output)
    }

    fn flight(&mut self, engine: &Engine) -> Result<Flight, Error> {
        const MOST_FLIGHTS: usize = 8;
        let raw = &self.device.raw;
        let done = noting_loss(unsafe { raw.get_semaphore_counter_value(engine.timeline) })?;
        let is_free = self
            .flights
            .front()
            .is_some_and(|flight| flight.done <= done || self.flights.len() >= MOST_FLIGHTS);
        if is_free && let Some(mut flight) = self.flights.pop_front() {
            self.device.wait_for(engine.timeline, flight.done);
            unsafe {
                raw.destroy_video_session_parameters(std::mem::take(&mut flight.parameters));
                raw.reset_command_pool(flight.pool, vk::CommandPoolResetFlags::empty())?;
            }
            return Ok(flight);
        }
        let information = vk::CommandPoolCreateInfo::default()
            .flags(vk::CommandPoolCreateFlags::TRANSIENT)
            .queue_family_index(engine.family);
        let pool = unsafe { raw.create_command_pool(&information)? };
        let information = vk::CommandBufferAllocateInfo::default()
            .command_pool(pool)
            .command_buffer_count(1);
        Ok(Flight {
            pool,
            commands: unsafe { raw.allocate_command_buffers(&information)? }[0],
            bitstream: None,
            parameters: vk::VideoSessionParametersKHR::null(),
            done: 0,
        })
    }

    fn fill(&self, flight: &mut Flight, data: &[u8]) -> Result<(vk::Buffer, u64), Error> {
        const LEAST_LEN: u64 = 1 << 18;
        let len = (data.len() as u64).next_multiple_of(self.limits.len_step);
        if flight
            .bitstream
            .as_ref()
            .is_none_or(|buffer| buffer.len < len)
        {
            if let Some(old) = flight.bitstream.take() {
                old.destroy(self.device);
            }
            let room = (len + len / 2).max(LEAST_LEN);
            let room = room.next_multiple_of(self.limits.len_step);
            let made = self.codec.with_profile(|profile| {
                let profiles = [*profile];
                let mut list = vk::VideoProfileListInfoKHR::default().profiles(&profiles);
                Buffer::for_video(self.device, room, &mut list)
            })?;
            flight.bitstream = Some(made);
        }
        let buffer = flight.bitstream.as_ref().ok_or(Error::NoGpu)?;
        let mapped = buffer.mapped.ok_or(Error::NoGpu)? as *mut u8;
        unsafe {
            mapped.copy_from_nonoverlapping(data.as_ptr(), data.len());
            mapped
                .add(data.len())
                .write_bytes(0, (len as usize) - data.len());
        }
        Ok((buffer.raw, len))
    }

    pub(crate) fn decode(
        &mut self,
        picture: &Picture,
        bitstream: &Bitstream,
    ) -> Result<Decoded, Error> {
        const TOO_LARGE: Error = Error::Call(vk::Result::ERROR_FORMAT_NOT_SUPPORTED);
        let device = self.device;
        let engine = device.video.as_ref().ok_or(Error::NoGpu)?;
        let [width, height] = picture.size;
        if width > self.extent.width || height > self.extent.height {
            return Err(TOO_LARGE);
        }
        let is_second_field = super::session::is_second_field(picture);
        let slot = self.choose_slot(picture, is_second_field)?;
        let output = if self.limits.is_distinct || picture.changes_output() {
            Some(self.choose_output(engine, is_second_field)?)
        } else {
            None
        };
        let written = output.and_then(|output| self.releases[output].take());
        let readers = { self.readers.drain(..).chain(written) };
        let reads: Vec<_> = readers.filter_map(|reader| reader.last()).collect();
        let waits: Vec<_> = reads
            .iter()
            .map(|read| {
                vk::SemaphoreSubmitInfo::default()
                    .semaphore(read.timeline.raw)
                    .value(read.count)
                    .stage_mask(vk::PipelineStageFlags2::ALL_COMMANDS)
            })
            .collect();
        let mut flight = self.flight(engine)?;
        let recorded = self.record(&mut flight, picture, bitstream, slot, output);
        let done = recorded.and_then(|()| engine.submit(device, flight.commands, &waits));
        flight.done = *done.as_ref().unwrap_or(&0);
        self.flights.push_back(flight);
        let count = done?;
        self.is_fresh = false;
        self.slots[slot] = Some(Kept {
            name: self.own_name(picture),
            info: picture.info,
            size: picture.size,
        });
        let release = Arc::<Release>::default();
        let (image, layer, layout) = match (output, &self.outputs) {
            (Some(output), Some(outputs)) => {
                self.releases[output] = Some(release.clone());
                let layout = vk::ImageLayout::VIDEO_DECODE_DST_KHR;
                (outputs.image, output, layout)
            }
            _ => {
                self.readers.push(release.clone());
                let layout = vk::ImageLayout::VIDEO_DECODE_DPB_KHR;
                (self.references.image, slot, layout)
            }
        };
        Ok(Decoded {
            image,
            layer: layer as u32,
            size: picture.size,
            layout,
            ready: (engine.timeline, count),
            release: Reading(release),
        })
    }

    fn record(
        &self,
        flight: &mut Flight,
        picture: &Picture,
        bitstream: &Bitstream,
        slot: usize,
        output: Option<usize>,
    ) -> Result<(), Error> {
        let raw = &self.device.raw;
        let (buffer, len) = self.fill(flight, &bitstream.data)?;
        flight.parameters = self.session.parameters(self.device, picture)?;
        let commands = flight.commands;
        let information = vk::CommandBufferBeginInfo::default()
            .flags(vk::CommandBufferUsageFlags::ONE_TIME_SUBMIT);
        unsafe { raw.begin_command_buffer(commands, &information)? };
        self.prepare(
            commands,
            slot,
            output,
            super::session::is_second_field(picture),
        );

        let resource = |view: vk::ImageView, [width, height]: [u32; 2]| {
            vk::VideoPictureResourceInfoKHR::default()
                .coded_extent(vk::Extent2D { width, height })
                .image_view_binding(view)
        };
        let known: Vec<(usize, Kept)> = picture
            .references
            .iter()
            .filter_map(|reference| {
                let slot = self.slot_of(self.name(reference.surface))?;
                let kept = self.slots[slot]?;
                Some((
                    slot,
                    Kept {
                        info: reference.info,
                        ..kept
                    },
                ))
            })
            .collect();
        let resources: Vec<_> = known
            .iter()
            .map(|(slot, kept)| resource(self.references.views[*slot], kept.size))
            .collect();
        let own = resource(self.references.views[slot], picture.size);
        let target = match (output, &self.outputs) {
            (Some(output), Some(outputs)) => resource(outputs.views[output], picture.size),
            _ => own,
        };
        let slot_of = |surface: u8| {
            let name = self.name(surface);
            { known.iter() }
                .find(|(_, kept)| kept.name == name)
                .map(|(slot, _)| *slot as i32)
        };
        with_picture(
            picture,
            &known,
            bitstream,
            &slot_of,
            |infos, own_info, next| {
                let mut slots: Vec<_> = known
                    .iter()
                    .zip(&resources)
                    .zip(infos)
                    .map(
                        |(((slot, _), resource), info)| vk::VideoReferenceSlotInfoKHR {
                            p_next: *info,
                            ..vk::VideoReferenceSlotInfoKHR::default()
                                .slot_index(*slot as i32)
                                .picture_resource(resource)
                        },
                    )
                    .collect();
                let setup = vk::VideoReferenceSlotInfoKHR {
                    p_next: own_info,
                    ..vk::VideoReferenceSlotInfoKHR::default()
                        .slot_index(slot as i32)
                        .picture_resource(&own)
                };
                let references = slots.clone();
                let is_known = known.iter().any(|(known, _)| *known == slot);
                if !is_known {
                    slots.push(vk::VideoReferenceSlotInfoKHR {
                        slot_index: -1,
                        ..setup
                    });
                }
                let begin = vk::VideoBeginCodingInfoKHR::default()
                    .video_session(self.session.raw)
                    .video_session_parameters(flight.parameters)
                    .reference_slots(&slots);
                let reset = vk::VideoCodingControlInfoKHR::default()
                    .flags(vk::VideoCodingControlFlagsKHR::RESET);
                let decode = vk::VideoDecodeInfoKHR {
                    p_next: next,
                    ..vk::VideoDecodeInfoKHR::default()
                        .src_buffer(buffer)
                        .src_buffer_range(len)
                        .dst_picture_resource(target)
                        .setup_reference_slot(&setup)
                        .reference_slots(&references)
                };
                unsafe {
                    raw.cmd_begin_video_coding(commands, &begin);
                    if self.is_fresh {
                        raw.cmd_control_video_coding(commands, &reset);
                    }
                    raw.cmd_decode_video(commands, &decode);
                    raw.cmd_end_video_coding(commands, &vk::VideoEndCodingInfoKHR::default());
                }
            },
        )?;
        unsafe { raw.end_command_buffer(commands)? };
        Ok(())
    }

    fn prepare(
        &self,
        commands: vk::CommandBuffer,
        slot: usize,
        output: Option<usize>,
        keeps_contents: bool,
    ) {
        use vk::ImageLayout as Layout;
        let stage = vk::PipelineStageFlags2::VIDEO_DECODE_KHR;
        let writes = vk::AccessFlags2::VIDEO_DECODE_WRITE_KHR;
        let all = writes | vk::AccessFlags2::VIDEO_DECODE_READ_KHR;
        let barrier = |image, layer: usize, layout| {
            vk::ImageMemoryBarrier2::default()
                .src_stage_mask(stage)
                .src_access_mask(writes)
                .dst_stage_mask(stage)
                .dst_access_mask(all)
                .old_layout(if keeps_contents {
                    layout
                } else {
                    Layout::UNDEFINED
                })
                .new_layout(layout)
                .src_queue_family_index(vk::QUEUE_FAMILY_IGNORED)
                .dst_queue_family_index(vk::QUEUE_FAMILY_IGNORED)
                .image(image)
                .subresource_range(range(layer as u32))
        };
        let mut images = vec![barrier(
            self.references.image,
            slot,
            Layout::VIDEO_DECODE_DPB_KHR,
        )];
        if let (Some(output), Some(outputs)) = (output, &self.outputs) {
            images.push(barrier(outputs.image, output, Layout::VIDEO_DECODE_DST_KHR));
        }
        let memory = [vk::MemoryBarrier2::default()
            .src_stage_mask(stage)
            .src_access_mask(writes)
            .dst_stage_mask(stage)
            .dst_access_mask(all)];
        let dependency = vk::DependencyInfo::default()
            .memory_barriers(&memory)
            .image_memory_barriers(&images);
        unsafe {
            self.device.raw.cmd_pipeline_barrier2(commands, &dependency);
        }
    }
}

impl Drop for Decoder {
    fn drop(&mut self) {
        let Some(engine) = &self.device.video else {
            return;
        };
        for release in self.releases.iter().flatten().chain(&self.readers) {
            if let Some(read) = release.last() {
                self.device.wait_for(read.timeline.raw, read.count);
            }
        }
        for mut flight in self.flights.drain(..) {
            self.device.wait_for(engine.timeline, flight.done);
            let parameters = std::mem::take(&mut flight.parameters);
            unsafe { self.device.raw.destroy_video_session_parameters(parameters) };
            if let Some(buffer) = flight.bitstream.take() {
                buffer.destroy(self.device);
            }
            unsafe { self.device.raw.destroy_command_pool(flight.pool) };
        }
        self.references.destroy(self.device);
        if let Some(outputs) = &self.outputs {
            outputs.destroy(self.device);
        }
        self.session.destroy(self.device);
    }
}
