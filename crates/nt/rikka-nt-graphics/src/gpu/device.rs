use std::os::fd::{AsRawFd as _, FromRawFd as _, IntoRawFd as _, OwnedFd};
use std::sync::OnceLock;
use std::sync::atomic::{AtomicUsize, Ordering};

use rikka_nt_kernel::subsystem::performance_counter_at;
use rikka_nt_shader::Processor;
use rikka_sync::Mutex;
use rikka_vulkan::vk;
use rikka_vulkan_memory::{Allocator, BlockSizes};

use super::abilities::Optional;
use super::binaries::{self, PipelineBinaries};
use super::generated::{self, Generated};
use super::heaps::Heaps;
use super::kernels::Kernels;
use super::requirements::{EXTENSIONS, Needed};
use super::resolving::Resolving;
use super::samplers::Samplers;
use super::{Abilities, Error, Format, Gpu, budget, cuda, is_lost, noting_loss, reachable};
use crate::shared::SharedSignal;
use crate::video::{self, Engine};

const MOST_QUEUES: u32 = 4;
const DETECTION_NANOSECONDS: u64 = 2_000_000_000;

pub(crate) struct Queue {
    pub(crate) raw: Mutex<vk::Queue>,
    pub(crate) family: u32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Work {
    Graphics,
    Compute,
}

pub(crate) struct Device {
    pub(crate) gpu: &'static Gpu,
    pub(crate) raw: rikka_vulkan::Device,
    pub(crate) binaries: Option<PipelineBinaries>,
    pub(crate) takes_program_memory: bool,
    pub(crate) family: u32,
    pub(crate) families: Vec<u32>,
    queues: Vec<Queue>,
    pub(super) samplers: Samplers,
    pub(super) replaced: rikka_vulkan::Replaced,
    pub(super) kernels: Kernels,
    pub(super) resolving: Resolving,
    pub(crate) generated: Option<Generated>,
    calibrates_clocks: bool,
    pub(crate) abilities: Abilities,
    pub(super) allocator: Allocator,
    pub(super) reachable: Option<Allocator>,
    pub(super) mapping: rikka_vulkan::Device,
    pub(crate) heaps: Heaps,
    pub(crate) video: Option<Engine>,
}

impl Device {
    pub(crate) fn current() -> Option<&'static Self> {
        static CURRENT: OnceLock<Option<Device>> = OnceLock::new();
        CURRENT
            .get_or_init(|| {
                Self::open(Gpu::current()?)
                    .inspect_err(|error| tracing::error!("failed to open device: {error}"))
                    .ok()
            })
            .as_ref()
    }

    #[allow(clippy::too_many_lines)]
    fn open(gpu: &'static Gpu) -> Result<Self, Error> {
        let instance = &gpu.instance;
        let families = unsafe { instance.device_queue_families(gpu.physical) };
        let wanted = vk::QueueFlags::GRAPHICS | vk::QueueFlags::COMPUTE;
        let family = families
            .iter()
            .position(|family| family.queue_flags.contains(wanted))
            .ok_or(Error::NoGpu)? as u32;
        let compute = families.iter().position(|family| {
            family.queue_flags.contains(vk::QueueFlags::COMPUTE)
                && !family.queue_flags.contains(vk::QueueFlags::GRAPHICS)
        });
        let all_bind_tiles = [Some(family as usize), compute]
            .into_iter()
            .flatten()
            .all(|index| {
                families[index]
                    .queue_flags
                    .contains(vk::QueueFlags::SPARSE_BINDING)
            });
        let used: Vec<(u32, u32)> = [Some(family as usize), compute]
            .into_iter()
            .flatten()
            .map(|index| {
                let count = families[index].queue_count.min(MOST_QUEUES);
                (index as u32, count)
            })
            .collect();
        let priorities = [1.0; MOST_QUEUES as usize];
        let decoding = video::find(gpu, &families);
        let queues: Vec<_> = used
            .iter()
            .map(|(family, count)| {
                vk::DeviceQueueCreateInfo::default()
                    .queue_family_index(*family)
                    .queue_priorities(&priorities[..*count as usize])
            })
            .chain(decoding.iter().map(|(family, _)| {
                vk::DeviceQueueCreateInfo::default()
                    .queue_family_index(*family)
                    .queue_priorities(&priorities[..1])
            }))
            .collect();
        let mut optional = Optional::default();
        let (mut abilities, extras) = Abilities::query(gpu, &mut optional);
        abilities.has_sparse_images &= all_bind_tiles;
        let copies_on = compute.unwrap_or(family as usize);
        abilities.has_copy_timestamps = families[copies_on].timestamp_valid_bits != 0;
        let mut names: vk::ExtensionSet = EXTENSIONS.into_iter().chain(extras).collect();
        let takes_any_vertices = gpu.has_extension(vk::Extension::ExtLegacyVertexAttributes);
        if takes_any_vertices {
            names.insert(vk::Extension::ExtLegacyVertexAttributes);
        }
        let has_generated = gpu.has_extension(generated::EXTENSION);
        if has_generated {
            names.insert(generated::EXTENSION);
        }
        if cuda::is_known(gpu) {
            names.extend(cuda::EXTENSIONS);
        }
        let video_names = decoding
            .as_ref()
            .map_or_else(Default::default, |(_, names)| *names);
        names.extend(video_names.iter());
        let needs_reachable = reachable::is_needed(gpu);
        if needs_reachable {
            names.insert(reachable::EXTENSION);
        }
        let has_binaries = gpu.links_shaders() && gpu.has_extension(binaries::EXTENSION);
        if has_binaries {
            names.insert(binaries::EXTENSION);
        }
        let has_calibration = calibrates_clocks(gpu);
        if has_calibration {
            names.insert(vk::Extension::KhrCalibratedTimestamps);
        }

        let has_program_memory = gpu.has_extension(vk::Extension::ExtExternalMemoryHost);
        if has_program_memory {
            names.insert(vk::Extension::ExtExternalMemoryHost);
        }

        let mut dynamic2 = vk::PhysicalDeviceExtendedDynamicState2FeaturesEXT::default();
        let mut dynamic3 = vk::PhysicalDeviceExtendedDynamicState3FeaturesEXT::default();
        let mut vertex_input = vk::PhysicalDeviceVertexInputDynamicStateFeaturesEXT::default();
        let mut supported = vk::PhysicalDeviceFeatures2::default()
            .push_next(&mut dynamic2)
            .push_next(&mut dynamic3)
            .push_next(&mut vertex_input);
        unsafe { instance.get_physical_device_features2(gpu.physical, &mut supported) };
        if !dynamic3
            .extended_dynamic_state3_sample_locations_enable
            .get()
        {
            abilities.sample_grid = 0;
        }
        for next in [
            &mut dynamic2.p_next,
            &mut dynamic3.p_next,
            &mut vertex_input.p_next,
        ] {
            *next = std::ptr::null_mut();
        }
        let mut any_vertices = vk::PhysicalDeviceLegacyVertexAttributesFeaturesEXT::default()
            .legacy_vertex_attributes(true);
        if takes_any_vertices {
            vertex_input.p_next = (&raw mut any_vertices).cast();
        }
        let mut needed = Needed::turned_on();
        needed.first.storage_buffer16_bit_access = abilities.has_short_numbers.into();
        needed.second.shader_float16 = abilities.has_short_numbers.into();
        needed.second.shader_buffer_int64_atomics = abilities.has_long_atomics.into();
        needed.second.shader_shared_int64_atomics = abilities.has_shared_long_atomics.into();
        needed.third.subgroup_size_control = abilities.has_waves.into();
        needed.third.compute_full_subgroups = abilities.has_waves.into();
        let mut features = vk::PhysicalDeviceFeatures2::default()
            .features(gpu.features)
            .push_next(&mut dynamic2)
            .push_next(&mut dynamic3)
            .push_next(&mut vertex_input);
        features.p_next = needed.link(features.p_next);
        let mut commands = vk::PhysicalDeviceDeviceGeneratedCommandsFeaturesEXT::default()
            .device_generated_commands(true);
        if has_generated {
            features = features.push_next(&mut commands);
        }
        let mut captures =
            vk::PhysicalDevicePipelineBinaryFeaturesKHR::default().pipeline_binaries(true);
        if has_binaries {
            features = features.push_next(&mut captures);
        }
        let mut placed = reachable::features();
        if needs_reachable {
            features = features.push_next(&mut placed);
        }
        let mut decodes_vp9 =
            vk::PhysicalDeviceVideoDecodeVP9FeaturesKHR::default().video_decode_vp9(true);
        if video_names.contains(vk::Extension::KhrVideoDecodeVp9) {
            features = features.push_next(&mut decodes_vp9);
        }
        (features.p_next, _) = optional.link(gpu, features.p_next);
        let names = names.names();
        let mut information = vk::DeviceCreateInfo::default()
            .queue_create_infos(&queues)
            .enabled_extension_names(&names)
            .push_next(&mut features);
        let mut own_cache = binaries::own_cache_turned_off(gpu);
        if has_binaries {
            information = information.push_next(&mut own_cache);
        }
        let raw = unsafe { instance.create_device(gpu.physical, &information)? };

        let allocator = |device: rikka_vulkan::Device, block_len: u64| {
            let sizes = BlockSizes {
                first: block_len,
                largest_device: block_len,
                largest_host: block_len,
            };
            Allocator::new(instance, gpu.physical, &device, sizes)
        };
        let mapping = if needs_reachable {
            reachable::device(&raw)
        } else {
            raw.clone()
        };
        let reachable = if needs_reachable {
            const BLOCK_LEN: u64 = 16 << 20;
            let limited = budget::limited::<{ budget::REACHABLE }>(gpu, &mapping);
            Some(allocator(limited, BLOCK_LEN))
        } else {
            None
        };
        const BLOCK_LEN: u64 = 64 << 20;
        let limited = budget::limited::<{ budget::PLAIN }>(gpu, &raw);
        let allocator = allocator(limited, BLOCK_LEN);
        let families: Vec<u32> = used.iter().map(|(family, _)| *family).collect();
        let video = decoding
            .map(|(family, _)| -> Result<_, Error> {
                Ok(Engine::new(&raw, family, &families, timeline(&raw, 0)?))
            })
            .transpose()?;
        Ok(Self {
            video,
            binaries: has_binaries.then(|| PipelineBinaries::new(&raw)),
            takes_program_memory: has_program_memory,
            heaps: Heaps::new(gpu, &raw),
            queues: used
                .iter()
                .flat_map(|(family, count)| (0..*count).map(|index| (*family, index)))
                .map(|(family, index)| Queue {
                    raw: Mutex::new(unsafe { raw.get_device_queue(family, index) }),
                    family,
                })
                .collect(),
            families,
            samplers: Samplers::default(),
            replaced: unsafe { instance.replaced(raw.handle()) },
            kernels: Kernels::default(),
            resolving: Resolving::default(),
            generated: has_generated.then(|| Generated::new(&raw)),
            calibrates_clocks: has_calibration,
            abilities,
            allocator,
            reachable,
            mapping,
            family,
            gpu,
            raw,
        })
    }

    pub(crate) fn create_buffer(
        &self,
        len: u64,
        usage: vk::BufferUsageFlags2,
        flags: vk::BufferCreateFlags,
        source: vk::ExternalMemoryHandleTypeFlags,
    ) -> Result<vk::Buffer, Error> {
        let mut all_usage = vk::BufferUsageFlags2CreateInfo::default()
            .usage(usage | vk::BufferUsageFlags2::SHADER_DEVICE_ADDRESS);
        let mut external = vk::ExternalMemoryBufferCreateInfo::default().handle_types(source);
        let mut information = vk::BufferCreateInfo::default()
            .size(len)
            .flags(flags)
            .push_next(&mut all_usage);
        if !source.is_empty() {
            information = information.push_next(&mut external);
        }
        if self.families.len() > 1 {
            information = information
                .sharing_mode(vk::SharingMode::CONCURRENT)
                .queue_family_indices(&self.families);
        }
        Ok(unsafe { self.raw.create_buffer(&information)? })
    }

    pub(crate) fn timeline_from(&self, value: u64) -> Result<vk::Semaphore, Error> {
        timeline(&self.raw, value)
    }

    pub(crate) fn exported_timeline(
        &self,
        value: u64,
    ) -> Result<(vk::Semaphore, SharedSignal), Error> {
        let mut export = vk::ExportSemaphoreCreateInfo::default().handle_types(OF_FILE);
        let semaphore = timeline_with(&self.raw, value, &mut export)?;
        let request = vk::SemaphoreGetFdInfoKHR::default()
            .semaphore(semaphore)
            .handle_type(OF_FILE);
        let file = unsafe { self.raw.get_semaphore_fd(&request) }
            .inspect_err(|_| unsafe { self.raw.destroy_semaphore(semaphore) })?;
        let file = unsafe { OwnedFd::from_raw_fd(file) };
        Ok((semaphore, SharedSignal::new(file)))
    }

    pub(crate) fn imported_timeline(&self, signal: &SharedSignal) -> Result<vk::Semaphore, Error> {
        let file = signal.file()?;
        let semaphore = self.timeline_from(0)?;
        let information = vk::ImportSemaphoreFdInfoKHR::default()
            .semaphore(semaphore)
            .handle_type(OF_FILE)
            .fd(file.as_raw_fd());
        unsafe { self.raw.import_semaphore_fd(&information) }
            .inspect_err(|_| unsafe { self.raw.destroy_semaphore(semaphore) })?;
        let _ = file.into_raw_fd();
        Ok(semaphore)
    }

    pub(crate) fn rays(&self) -> Option<&rikka_vulkan::Device> {
        self.abilities.has_rays.then_some(&self.raw)
    }

    pub(crate) fn main_queue(&self) -> &Queue {
        &self.queues[0]
    }

    pub(crate) fn queue(&self, work: Work) -> &Queue {
        static NEXT: AtomicUsize = AtomicUsize::new(0);
        let family = match work {
            Work::Graphics => self.families[0],
            Work::Compute => self.families.get(1).copied().unwrap_or(self.families[0]),
        };
        let fitting: Vec<&Queue> = self
            .queues
            .iter()
            .filter(|queue| queue.family == family)
            .collect();
        fitting[NEXT.fetch_add(1, Ordering::Relaxed) % fitting.len()]
    }

    pub(crate) fn clock_frequency(&self) -> u64 {
        const NANOSECONDS: f64 = 1e9;
        (NANOSECONDS / f64::from(self.gpu.properties.limits.timestamp_period)).round() as u64
    }

    pub(crate) fn processor(&self) -> Processor {
        Processor {
            has_byte_pointers: self.abilities.has_byte_pointers,
            keeps_special_numbers: self.abilities.keeps_special_numbers,
            derives_as_khronos: self.abilities.derives_as_khronos,
        }
    }

    pub(crate) fn clocks(&self) -> Result<Option<(u64, u64)>, Error> {
        if !self.calibrates_clocks {
            return Ok(None);
        }
        let wanted =
            CLOCKS.map(|domain| vk::CalibratedTimestampInfoKHR::default().time_domain(domain));
        let (times, _) = unsafe { self.raw.get_calibrated_timestamps(&wanted)? };
        Ok(Some((times[0], performance_counter_at(times[1]) as u64)))
    }

    pub(crate) fn bias_depth(
        &self,
        commands: vk::CommandBuffer,
        format: Option<Format>,
        [bias, clamp, slope]: [f32; 3],
    ) {
        let is_stand_in = format.is_some_and(|format| format.is_real_for_24_bits());
        if self.abilities.has_depth_bias_units && is_stand_in {
            let mut units = vk::DepthBiasRepresentationInfoEXT::default()
                .depth_bias_representation(
                    vk::DepthBiasRepresentationEXT::LEAST_REPRESENTABLE_VALUE_FORCE_UNORM,
                );
            let information = vk::DepthBiasInfoEXT::default()
                .depth_bias_constant_factor(bias)
                .depth_bias_clamp(clamp)
                .depth_bias_slope_factor(slope)
                .push_next(&mut units);
            unsafe { self.raw.cmd_set_depth_bias2(commands, &information) };
        } else {
            unsafe { self.raw.cmd_set_depth_bias(commands, bias, clamp, slope) };
        }
    }

    pub(crate) fn wait_until_idle(&self) {
        self.probe_queues();
        if is_lost() {
            return;
        }
        let _queues: Vec<_> = self.queues.iter().map(|queue| queue.raw.lock()).collect();
        report_wait(unsafe { self.raw.device_wait_idle() });
    }

    pub(crate) fn wait_for(&self, timeline: vk::Semaphore, count: u64) {
        let (semaphores, values) = ([timeline], [count]);
        let information = vk::SemaphoreWaitInfo::default()
            .semaphores(&semaphores)
            .values(&values);
        let done = loop {
            let waited = unsafe {
                self.raw
                    .wait_semaphores(&information, DETECTION_NANOSECONDS)
            };
            match waited {
                Err(vk::Result::TIMEOUT) if !is_lost() => self.probe_queues(),
                done => break done,
            }
        };
        report_wait(done);
    }

    fn probe_queues(&self) {
        for queue in &self.queues {
            let handed = {
                let raw = queue.raw.lock();
                unsafe { self.raw.queue_submit2(*raw, &[], vk::Fence::null()) }
            };
            if noting_loss(handed).is_err() {
                return;
            }
        }
    }
}

fn report_wait(done: Result<(), vk::Result>) {
    match noting_loss(done) {
        Ok(()) | Err(vk::Result::ERROR_DEVICE_LOST) => {}
        Err(_) if is_lost() => {}
        Err(error) => tracing::error!("failed to wait for graphics processor: {error}"),
    }
}

const CLOCKS: [vk::TimeDomainKHR; 2] = [
    vk::TimeDomainKHR::DEVICE,
    vk::TimeDomainKHR::CLOCK_MONOTONIC,
];

fn calibrates_clocks(gpu: &Gpu) -> bool {
    if !gpu.has_extension(vk::Extension::KhrCalibratedTimestamps) {
        return false;
    }
    let known = unsafe {
        gpu.instance
            .get_physical_device_calibrateable_time_domains(gpu.physical)
    };
    known.is_ok_and(|known| CLOCKS.iter().all(|clock| known.contains(clock)))
}

const OF_FILE: vk::ExternalSemaphoreHandleTypeFlags =
    vk::ExternalSemaphoreHandleTypeFlags::OPAQUE_FD;

fn timeline(device: &rikka_vulkan::Device, value: u64) -> Result<vk::Semaphore, Error> {
    let mut nothing = vk::ExportSemaphoreCreateInfo::default();
    timeline_with(device, value, &mut nothing)
}

fn timeline_with(
    device: &rikka_vulkan::Device,
    value: u64,
    export: &mut vk::ExportSemaphoreCreateInfo<'_>,
) -> Result<vk::Semaphore, Error> {
    let mut kind = vk::SemaphoreTypeCreateInfo::default()
        .semaphore_type(vk::SemaphoreType::TIMELINE)
        .initial_value(value);
    let information = vk::SemaphoreCreateInfo::default()
        .push_next(&mut kind)
        .push_next(export);
    Ok(unsafe { device.create_semaphore(&information)? })
}

impl std::fmt::Debug for Device {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.debug_struct("Device").finish_non_exhaustive()
    }
}
