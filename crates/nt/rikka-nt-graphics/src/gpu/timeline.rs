use std::sync::atomic::{AtomicU64, Ordering};

use rikka_vulkan::vk;

use super::{Device, Error, is_lost, noting_loss};

#[derive(Debug)]
pub(crate) struct Timeline {
    device: &'static Device,
    pub(crate) raw: vk::Semaphore,
    submitted: AtomicU64,
    known_finished: AtomicU64,
}

impl Timeline {
    pub(crate) fn new(device: &'static Device) -> Result<Self, Error> {
        Ok(Self {
            device,
            raw: device.timeline_from(0)?,
            submitted: AtomicU64::new(0),
            known_finished: AtomicU64::new(0),
        })
    }

    pub(crate) fn submit(
        &self,
        commands: vk::CommandBuffer,
        waits: &[vk::SemaphoreSubmitInfo],
        signals: &[vk::SemaphoreSubmitInfo],
    ) -> Result<u64, Error> {
        let queue = self.device.main_queue().raw.lock();
        let count = self.next();
        let buffers = [vk::CommandBufferSubmitInfo::default().command_buffer(commands)];
        let mut all_signals = signals.to_vec();
        all_signals.push(
            vk::SemaphoreSubmitInfo::default()
                .semaphore(self.raw)
                .value(count)
                .stage_mask(vk::PipelineStageFlags2::ALL_COMMANDS),
        );
        let submission = vk::SubmitInfo2::default()
            .wait_semaphore_infos(waits)
            .command_buffer_infos(&buffers)
            .signal_semaphore_infos(&all_signals);
        noting_loss(unsafe {
            self.device
                .raw
                .queue_submit2(*queue, &[submission], vk::Fence::null())
        })?;
        self.submitted.store(count, Ordering::Release);
        Ok(count)
    }

    pub(crate) fn submitted(&self) -> u64 {
        self.submitted.load(Ordering::Acquire)
    }

    pub(crate) fn next(&self) -> u64 {
        self.submitted() + 1
    }

    pub(crate) fn finished(&self) -> u64 {
        let count = unsafe { self.device.raw.get_semaphore_counter_value(self.raw) };
        let count = noting_loss(count).unwrap_or_default();
        let count = if is_lost() { u64::MAX } else { count };
        self.known_finished.fetch_max(count, Ordering::Relaxed);
        count
    }

    pub(crate) fn known_finished(&self) -> u64 {
        self.known_finished.load(Ordering::Relaxed)
    }

    pub(crate) fn is_finished(&self, count: u64) -> bool {
        self.known_finished() >= count || self.finished() >= count
    }

    pub(crate) fn wait(&self, count: u64) {
        if !self.is_finished(count) {
            self.device.wait_for(self.raw, count);
        }
    }
}

impl Drop for Timeline {
    fn drop(&mut self) {
        unsafe { self.device.raw.destroy_semaphore(self.raw) };
    }
}
