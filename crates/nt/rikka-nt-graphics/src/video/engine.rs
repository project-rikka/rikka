use std::sync::OnceLock;
use std::sync::atomic::{AtomicU64, Ordering};

use rikka_nt_video::Profile;
use rikka_sync::Mutex;
use rikka_vulkan::vk;

use super::codec::Codec;
use crate::gpu::{Device, Error, Gpu, noting_loss};

pub(crate) struct Engine {
    pub(super) family: u32,
    pub(super) families: Vec<u32>,
    raw: Mutex<vk::Queue>,
    pub(super) timeline: vk::Semaphore,
    submitted: AtomicU64,
    limits: [OnceLock<Option<Limits>>; 7],
}

#[derive(Clone, Copy, Debug)]
pub(crate) struct Limits {
    pub(crate) most: vk::Extent2D,
    pub(super) step: vk::Extent2D,
    pub(super) len_step: u64,
    pub(super) slots: u32,
    pub(super) references: u32,
    pub(super) header: vk::ExtensionProperties,
    pub(super) is_distinct: bool,
}

pub(crate) fn find(
    gpu: &Gpu,
    families: &[vk::QueueFamilyProperties],
) -> Option<(u32, vk::ExtensionSet)> {
    const NEEDED: [vk::Extension; 2] = [
        vk::Extension::KhrVideoQueue,
        vk::Extension::KhrVideoDecodeQueue,
    ];
    const CODECS: [vk::Extension; 4] = [
        vk::Extension::KhrVideoDecodeH264,
        vk::Extension::KhrVideoDecodeH265,
        vk::Extension::KhrVideoDecodeAv1,
        vk::Extension::KhrVideoDecodeVp9,
    ];
    let family = families.iter().position(|family| {
        family
            .queue_flags
            .contains(vk::QueueFlags::VIDEO_DECODE_KHR)
    })?;
    if !NEEDED.into_iter().all(|name| gpu.has_extension(name)) {
        return None;
    }
    let codecs: vk::ExtensionSet = CODECS
        .into_iter()
        .filter(|name| gpu.has_extension(*name))
        .collect();
    let mut names = codecs;
    names.extend(NEEDED);
    (codecs != vk::ExtensionSet::new()).then_some((family as u32, names))
}

impl Engine {
    pub(crate) fn new(
        raw: &rikka_vulkan::Device,
        family: u32,
        others: &[u32],
        timeline: vk::Semaphore,
    ) -> Self {
        let mut families = others.to_vec();
        families.push(family);
        Self {
            family,
            families,
            raw: Mutex::new(unsafe { raw.get_device_queue(family, 0) }),
            timeline,
            submitted: AtomicU64::new(0),
            limits: std::array::from_fn(|_| OnceLock::new()),
        }
    }

    pub(crate) fn limits(&self, gpu: &Gpu, profile: Profile, is_deep: bool) -> Option<Limits> {
        let codec = Codec::new(profile, is_deep);
        let index = codec.index();
        *self.limits[index].get_or_init(|| {
            let is_there = gpu.has_extension(codec.extension());
            let limits = is_there.then(|| self.query(gpu, codec)).flatten();
            tracing::debug!(?codec, ?limits, "video decoding");
            limits
        })
    }

    fn query(&self, gpu: &Gpu, codec: Codec) -> Option<Limits> {
        let mut found = codec.with_capabilities(|next| {
            let mut decoding = vk::VideoDecodeCapabilitiesKHR {
                p_next: next,
                ..vk::VideoDecodeCapabilitiesKHR::default()
            };
            let mut found = vk::VideoCapabilitiesKHR {
                p_next: (&raw mut decoding).cast(),
                ..vk::VideoCapabilitiesKHR::default()
            };
            let answer = codec.with_profile(|profile| unsafe {
                gpu.instance.get_physical_device_video_capabilities(
                    gpu.physical,
                    profile,
                    &mut found,
                )
            });
            answer.is_ok().then_some((found, decoding.flags))
        })?;
        found.0.p_next = std::ptr::null_mut();
        let (found, flags) = found;
        Some(Limits {
            most: found.max_coded_extent,
            step: found.picture_access_granularity,
            len_step: found.min_bitstream_buffer_size_alignment.max(1),
            slots: found.max_dpb_slots,
            references: found.max_active_reference_pictures,
            header: found.std_header_version,
            is_distinct: flags.contains(vk::VideoDecodeCapabilityFlagsKHR::DPB_AND_OUTPUT_DISTINCT),
        })
    }

    pub(super) fn submit(
        &self,
        device: &Device,
        commands: vk::CommandBuffer,
        waits: &[vk::SemaphoreSubmitInfo<'_>],
    ) -> Result<u64, Error> {
        let queue = self.raw.lock();
        let count = self.submitted.load(Ordering::Relaxed) + 1;
        let buffers = [vk::CommandBufferSubmitInfo::default().command_buffer(commands)];
        let signals = [vk::SemaphoreSubmitInfo::default()
            .semaphore(self.timeline)
            .value(count)
            .stage_mask(vk::PipelineStageFlags2::ALL_COMMANDS)];
        let submission = vk::SubmitInfo2::default()
            .wait_semaphore_infos(waits)
            .command_buffer_infos(&buffers)
            .signal_semaphore_infos(&signals);
        noting_loss(unsafe {
            device
                .raw
                .queue_submit2(*queue, &[submission], vk::Fence::null())
        })?;
        self.submitted.store(count, Ordering::Release);
        Ok(count)
    }
}
