use std::collections::{BTreeMap, HashMap};
use std::ffi::c_void;
use std::os::fd::{AsFd as _, FromRawFd as _, OwnedFd};
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{Duration, Instant};

use rikka_nt_graphics::{
    ColorSpace, Coloring, ExportedImage, Frame, Maker, Mastering, Pace, Picture, Wanted, screen,
};
use rikka_sync::{Condvar, Mutex};
use rikka_syncobj::Handle;
use rikka_vulkan::vk;

use crate::chain::chained;
use crate::device::{Device, Showing, known, of_queue};
use crate::instance::{give, result};
use crate::latency::Latency;
use crate::surface::{
    LEAST_IMAGES, color_space, extent_of, features_for, modifiers_for, shown_format, window_of,
};

const FOREVER: Duration = Duration::from_secs(1 << 30);

#[derive(Debug)]
struct Slot {
    picture: Arc<Picture>,
    exported: ExportedImage,
    finished: vk::Semaphore,
    handovers: HashMap<u32, vk::CommandBuffer>,
    timeline: Handle,
    point: u64,
    is_acquired: bool,
    age: u64,
}

struct State {
    slots: Vec<Slot>,
    pools: HashMap<u32, vk::CommandPool>,
    number: u64,
    named: BTreeMap<u64, u64>,
    mode: vk::PresentModeKHR,
    coloring: Coloring,
    is_retired: bool,
}

pub(crate) struct Swapchain {
    device: Arc<Device>,
    window: u64,
    extent: vk::Extent2D,
    shape: Shape,
    state: Mutex<State>,
    returned: Condvar,
    pace: Arc<Pace>,
    pub(crate) latency: Latency,
}

pub(crate) struct Place {
    pub(crate) picture: Arc<Picture>,
    pub(crate) wanted: Shape,
}

#[derive(Clone, Debug)]
pub(crate) struct Shape {
    pub(crate) flags: vk::ImageCreateFlags,
    pub(crate) usage: vk::ImageUsageFlags,
    pub(crate) view_formats: Vec<vk::Format>,
}

static ALL: Mutex<Option<HashMap<vk::SwapchainKHR, Arc<Swapchain>>>> = Mutex::new(None);

pub(crate) fn find(swapchain: vk::SwapchainKHR) -> Option<Arc<Swapchain>> {
    ALL.lock().as_ref()?.get(&swapchain).cloned()
}

fn is_in_turn(mode: vk::PresentModeKHR) -> bool {
    matches!(
        mode,
        vk::PresentModeKHR::FIFO | vk::PresentModeKHR::FIFO_RELAXED
    )
}

fn failed(error: &std::io::Error) -> vk::Result {
    tracing::warn!("failed to share picture: {error}");
    vk::Result::ERROR_OUT_OF_HOST_MEMORY
}

impl Slot {
    fn new(
        device: &Device,
        showing: &Showing,
        wanted: &Wanted<'_>,
        drm: u32,
    ) -> Result<Self, vk::Result> {
        static NEXT_KEY: AtomicU64 = AtomicU64::new(1 << 40);
        let maker = Maker {
            raw: &device.raw,
            memory_types: &device.memory_types,
        };
        let (exported, shared) = maker.image(wanted)?;
        let mut export = vk::ExportSemaphoreCreateInfo::default()
            .handle_types(vk::ExternalSemaphoreHandleTypeFlags::SYNC_FD);
        let information = vk::SemaphoreCreateInfo::default().push_next(&mut export);
        let finished = unsafe { device.raw.create_semaphore(&information)? };
        let (timeline, timeline_file) = showing.node.timeline().map_err(|error| failed(&error))?;
        Ok(Self {
            picture: Arc::new(Picture {
                key: NEXT_KEY.fetch_add(1, Ordering::Relaxed),
                memory: shared.file,
                timeline: timeline_file.into(),
                width: wanted.extent.width,
                height: wanted.extent.height,
                format: drm,
                modifier: shared.modifier,
                planes: shared.planes,
            }),
            exported,
            finished,
            handovers: HashMap::new(),
            timeline,
            point: 0,
            is_acquired: false,
            age: 0,
        })
    }
}

fn record_handover(
    device: &Device,
    pool: vk::CommandPool,
    family: u32,
    image: vk::Image,
) -> Result<vk::CommandBuffer, vk::Result> {
    let raw = &device.raw;
    let information = vk::CommandBufferAllocateInfo::default()
        .command_pool(pool)
        .command_buffer_count(1);
    let commands = unsafe { raw.allocate_command_buffers(&information)? }[0];
    let barrier = vk::ImageMemoryBarrier::default()
        .src_access_mask(vk::AccessFlags::MEMORY_WRITE)
        .old_layout(vk::ImageLayout::PRESENT_SRC_KHR)
        .new_layout(vk::ImageLayout::PRESENT_SRC_KHR)
        .src_queue_family_index(family)
        .dst_queue_family_index(vk::QUEUE_FAMILY_FOREIGN_EXT)
        .image(image)
        .subresource_range(vk::ImageSubresourceRange {
            aspect_mask: vk::ImageAspectFlags::COLOR,
            base_mip_level: 0,
            level_count: 1,
            base_array_layer: 0,
            layer_count: 1,
        });
    unsafe {
        raw.begin_command_buffer(commands, &vk::CommandBufferBeginInfo::default())?;
        device.replaced.cmd_pipeline_barrier(
            commands,
            vk::PipelineStageFlags::ALL_COMMANDS,
            vk::PipelineStageFlags::BOTTOM_OF_PIPE,
            vk::DependencyFlags::empty(),
            &[],
            &[],
            &[barrier],
        );
        raw.end_command_buffer(commands)?;
    }
    Ok(commands)
}

impl State {
    fn handover(
        &mut self,
        device: &Device,
        index: usize,
        family: u32,
    ) -> Result<vk::CommandBuffer, vk::Result> {
        if let Some(commands) = self.slots[index].handovers.get(&family) {
            return Ok(*commands);
        }
        let pool = match self.pools.get(&family) {
            Some(pool) => *pool,
            None => {
                let information = vk::CommandPoolCreateInfo::default().queue_family_index(family);
                let pool = unsafe { device.raw.create_command_pool(&information)? };
                self.pools.insert(family, pool);
                pool
            }
        };
        let slot = &mut self.slots[index];
        let commands = record_handover(device, pool, family, slot.exported.image)?;
        slot.handovers.insert(family, commands);
        Ok(commands)
    }

    fn offered(&self) -> Vec<usize> {
        let mut offered: Vec<_> = (0..self.slots.len())
            .filter(|index| !self.slots[*index].is_acquired)
            .collect();
        offered.sort_by_key(|index| self.slots[*index].age);
        offered
    }
}

impl Swapchain {
    fn new(
        device: &Arc<Device>,
        asked: &vk::SwapchainCreateInfoKHR<'_>,
    ) -> Result<Self, vk::Result> {
        let showing = device
            .showing()
            .ok_or(vk::Result::ERROR_INITIALIZATION_FAILED)?;
        let window = window_of(asked.surface).ok_or(vk::Result::ERROR_SURFACE_LOST_KHR)?;
        let shown =
            shown_format(asked.image_format).ok_or(vk::Result::ERROR_FORMAT_NOT_SUPPORTED)?;
        let modifiers = modifiers_for(
            &device.instance,
            device.physical,
            shown,
            features_for(asked.image_usage),
        );
        if modifiers.is_empty() {
            return Err(vk::Result::ERROR_FORMAT_NOT_SUPPORTED);
        }
        let is_mutable = asked
            .flags
            .contains(vk::SwapchainCreateFlagsKHR::MUTABLE_FORMAT);
        let list = unsafe { chained::<vk::ImageFormatListCreateInfo<'_>>(asked.p_next) };
        let view_formats = match list.filter(|_| is_mutable) {
            Some(list) if list.view_format_count > 0 => unsafe {
                std::slice::from_raw_parts(list.p_view_formats, list.view_format_count as usize)
            },
            _ => &[],
        };
        let wanted = Wanted {
            extent: asked.image_extent,
            format: asked.image_format,
            layer_count: asked.image_array_layers,
            usage: asked.image_usage,
            flags: if is_mutable {
                vk::ImageCreateFlags::MUTABLE_FORMAT | vk::ImageCreateFlags::EXTENDED_USAGE
            } else {
                vk::ImageCreateFlags::empty()
            },
            view_formats,
            modifiers: &modifiers,
        };
        let shape = Shape {
            flags: wanted.flags,
            usage: wanted.usage,
            view_formats: view_formats.to_vec(),
        };
        let slots = (0..asked.min_image_count.max(LEAST_IMAGES))
            .map(|_| Slot::new(device, showing, &wanted, shown.drm))
            .collect::<Result<_, _>>()?;
        Ok(Self {
            device: device.clone(),
            window,
            extent: asked.image_extent,
            state: Mutex::new(State {
                slots,
                pools: HashMap::new(),
                number: 0,
                named: BTreeMap::new(),
                mode: asked.present_mode,
                coloring: Coloring {
                    space: color_space(asked.image_color_space),
                    mastering: None,
                },
                is_retired: false,
            }),
            returned: Condvar::new(),
            pace: Arc::default(),
            latency: Latency::default(),
            shape,
        })
    }

    pub(crate) fn place(&self, index: u32) -> Option<Place> {
        let state = self.state.lock();
        Some(Place {
            picture: state.slots.get(index as usize)?.picture.clone(),
            wanted: self.shape.clone(),
        })
    }

    pub(crate) fn waits_for_display(&self) -> bool {
        is_in_turn(self.state.lock().mode)
    }

    pub(crate) fn pace(&self) -> &Pace {
        &self.pace
    }

    fn wait_for(&self, name: u64, deadline: Instant) -> vk::Result {
        let mut state = self.state.lock();
        let number = loop {
            if let Some((_, number)) = state.named.range(name..).next() {
                break *number;
            }
            if state.is_retired {
                return vk::Result::ERROR_OUT_OF_DATE_KHR;
            }
            let left = deadline.saturating_duration_since(Instant::now());
            if left.is_zero() {
                return vk::Result::TIMEOUT;
            }
            state = self.returned.wait_timeout(state, left).0;
        };
        drop(state);
        if self.pace.wait_until_seen(number, deadline) {
            vk::Result::SUCCESS
        } else {
            vk::Result::TIMEOUT
        }
    }

    fn showing(&self) -> Result<&Showing, vk::Result> {
        self.device
            .showing()
            .ok_or(vk::Result::ERROR_INITIALIZATION_FAILED)
    }

    fn fits(&self) -> Result<bool, vk::Result> {
        let extent = extent_of(self.window).ok_or(vk::Result::ERROR_SURFACE_LOST_KHR)?;
        Ok(extent == self.extent)
    }

    fn take(&self, deadline: Instant) -> Result<usize, vk::Result> {
        let node = &self.showing()?.node;
        let mut state = self.state.lock();
        let late = || {
            if Instant::now() < deadline {
                None
            } else {
                Some(vk::Result::TIMEOUT)
            }
        };
        loop {
            let offered = state.offered();
            if offered.is_empty() {
                if let Some(late) = late() {
                    return Err(late);
                }
                let left = deadline.saturating_duration_since(Instant::now());
                state = self.returned.wait_timeout(state, left).0;
                continue;
            }
            let point = |index: &usize| (state.slots[*index].timeline, state.slots[*index].point);
            for index in &offered {
                let (timeline, point) = point(index);
                let is_free = point == 0
                    || node
                        .is_signaled(timeline, point)
                        .map_err(|error| failed(&error))?;
                if is_free {
                    state.slots[*index].is_acquired = true;
                    return Ok(*index);
                }
            }
            if let Some(late) = late() {
                return Err(late);
            }
            let (timelines, points): (Vec<_>, Vec<_>) = offered.iter().map(point).unzip();
            drop(state);
            node.first_ready(&timelines, &points, deadline)
                .map_err(|error| failed(&error))?
                .ok_or(vk::Result::TIMEOUT)?;
            state = self.state.lock();
        }
    }

    fn signal(&self, semaphore: vk::Semaphore, fence: vk::Fence) -> Result<(), vk::Result> {
        const SIGNALED: i32 = -1;
        if !semaphore.is_null() {
            let information = vk::ImportSemaphoreFdInfoKHR::default()
                .semaphore(semaphore)
                .flags(vk::SemaphoreImportFlags::TEMPORARY)
                .handle_type(vk::ExternalSemaphoreHandleTypeFlags::SYNC_FD)
                .fd(SIGNALED);
            unsafe { self.device.raw.import_semaphore_fd(&information)? };
        }
        if !fence.is_null() {
            let information = vk::ImportFenceFdInfoKHR::default()
                .fence(fence)
                .flags(vk::FenceImportFlags::TEMPORARY)
                .handle_type(vk::ExternalFenceHandleTypeFlags::SYNC_FD)
                .fd(SIGNALED);
            unsafe { self.device.raw.import_fence_fd(&information)? };
        }
        Ok(())
    }

    fn acquire(
        &self,
        timeout: u64,
        semaphore: vk::Semaphore,
        fence: vk::Fence,
    ) -> Result<usize, vk::Result> {
        if self.state.lock().is_retired || !self.fits()? {
            return Err(vk::Result::ERROR_OUT_OF_DATE_KHR);
        }
        let patience = Duration::from_nanos(timeout).min(FOREVER);
        let index = self
            .take(Instant::now() + patience)
            .map_err(|error| match error {
                vk::Result::TIMEOUT if timeout == 0 => vk::Result::NOT_READY,
                error => error,
            })?;
        self.signal(semaphore, fence)?;
        Ok(index)
    }

    fn present(
        &self,
        (queue, family): (vk::Queue, u32),
        index: usize,
        waits: &[vk::Semaphore],
        given: &Given,
    ) -> Result<(), vk::Result> {
        let showing = self.showing()?;
        let mut state = self.state.lock();
        let commands = [state.handover(&self.device, index, family)?];
        let stages = vec![vk::PipelineStageFlags::ALL_COMMANDS; waits.len()];
        let finished = [state.slots[index].finished];
        let submit = vk::SubmitInfo::default()
            .wait_semaphores(waits)
            .wait_dst_stage_mask(&stages)
            .command_buffers(&commands)
            .signal_semaphores(&finished);
        unsafe {
            self.device
                .replaced
                .queue_submit(queue, &[submit], given.fence)?
        };
        let request = vk::SemaphoreGetFdInfoKHR::default()
            .semaphore(finished[0])
            .handle_type(vk::ExternalSemaphoreHandleTypeFlags::SYNC_FD);
        let fence = unsafe { self.device.raw.get_semaphore_fd(&request)? };
        let fence = (fence >= 0).then(|| unsafe { OwnedFd::from_raw_fd(fence) });
        state.number += 1;
        let number = state.number;
        if let Some(name) = given.name {
            const MOST_NAMED: usize = 256;
            state.named.insert(name, number);
            if state.named.len() > MOST_NAMED {
                state.named.pop_first();
            }
            let finished = fence.as_ref().and_then(|fence| fence.try_clone().ok());
            self.latency.handed_over(name, number, finished);
        }
        if let Some(mode) = given.mode {
            state.mode = mode;
        }
        let (mode, coloring) = (state.mode, state.coloring);
        let slot = &mut state.slots[index];
        let (ready, free) = (slot.point + 1, slot.point + 2);
        slot.point = free;
        slot.age = number;
        slot.is_acquired = false;
        let timeline = slot.timeline;
        match &fence {
            Some(fence) => showing.node.signal_after(timeline, ready, fence.as_fd()),
            None => showing.node.signal(timeline, ready),
        }
        .map_err(|error| failed(&error))?;
        let picture = slot.picture.clone();
        let mut frame = Frame::new(picture, [ready, free], number, self.pace.clone());
        frame.coloring = coloring;
        frame.is_replaceable = !is_in_turn(mode);
        drop(state);
        self.returned.notify_all();
        let is_shown = screen().is_some_and(|screen| screen.show(self.window, frame));
        if !is_shown {
            return Ok(());
        }
        if is_in_turn(mode) {
            self.pace.wait_for(number.saturating_sub(1));
        }
        self.pace.hold_back();
        Ok(())
    }
}

#[derive(Clone, Copy, Debug, Default)]
struct Given {
    fence: vk::Fence,
    name: Option<u64>,
    mode: Option<vk::PresentModeKHR>,
}

impl Drop for Swapchain {
    fn drop(&mut self) {
        let state = self.state.lock();
        let raw = &self.device.raw;
        for slot in &state.slots {
            unsafe { raw.destroy_semaphore(slot.finished) };
            slot.exported.destroy(raw);
            if let Some(showing) = self.device.showing() {
                showing.node.forget(slot.timeline);
            }
        }
        for pool in state.pools.values() {
            unsafe { raw.destroy_command_pool(*pool) };
        }
    }
}

pub(crate) unsafe extern "C" fn create(
    device: vk::Device,
    asked: *const vk::SwapchainCreateInfoKHR<'_>,
    _allocator: *const c_void,
    swapchain: *mut vk::SwapchainKHR,
) -> vk::Result {
    static LAST: AtomicU64 = AtomicU64::new(0);
    let Some(device) = known(device) else {
        return vk::Result::ERROR_DEVICE_LOST;
    };
    let asked = unsafe { &*asked };
    if let Some(old) = find(asked.old_swapchain) {
        old.state.lock().is_retired = true;
        old.returned.notify_all();
    }
    match Swapchain::new(&device, asked) {
        Ok(made) => {
            let number = LAST.fetch_add(1, Ordering::Relaxed) + 1;
            let handle = vk::SwapchainKHR::from_raw(number);
            ALL.lock()
                .get_or_insert_default()
                .insert(handle, Arc::new(made));
            unsafe { *swapchain = handle };
            vk::Result::SUCCESS
        }
        Err(error) => {
            tracing::warn!("failed to make swapchain of Vulkan: {error}");
            error
        }
    }
}

pub(crate) unsafe extern "C" fn destroy(
    _device: vk::Device,
    swapchain: vk::SwapchainKHR,
    _allocator: *const c_void,
) {
    let gone = ALL.lock().as_mut().and_then(|all| all.remove(&swapchain));
    drop(gone);
}

pub(crate) unsafe extern "C" fn images(
    _device: vk::Device,
    swapchain: vk::SwapchainKHR,
    count: *mut u32,
    to: *mut vk::Image,
) -> vk::Result {
    let Some(swapchain) = find(swapchain) else {
        return vk::Result::ERROR_SURFACE_LOST_KHR;
    };
    let state = swapchain.state.lock();
    let images: Vec<_> = state.slots.iter().map(|slot| slot.exported.image).collect();
    unsafe { give(&images, count, to) }
}

pub(crate) unsafe extern "C" fn acquire(
    _device: vk::Device,
    swapchain: vk::SwapchainKHR,
    timeout: u64,
    semaphore: vk::Semaphore,
    fence: vk::Fence,
    index: *mut u32,
) -> vk::Result {
    let Some(swapchain) = find(swapchain) else {
        return vk::Result::ERROR_SURFACE_LOST_KHR;
    };
    let taken = swapchain.acquire(timeout, semaphore, fence);
    result(taken.map(|taken| unsafe { *index = taken as u32 }))
}

pub(crate) unsafe extern "C" fn acquire_next(
    device: vk::Device,
    asked: *const vk::AcquireNextImageInfoKHR<'_>,
    index: *mut u32,
) -> vk::Result {
    let asked = unsafe { &*asked };
    let (swapchain, timeout) = (asked.swapchain, asked.timeout);
    unsafe {
        acquire(
            device,
            swapchain,
            timeout,
            asked.semaphore,
            asked.fence,
            index,
        )
    }
}

unsafe fn given(asked: &vk::PresentInfoKHR<'_>, index: usize) -> Given {
    let next = asked.p_next;
    unsafe {
        let names = chained::<vk::PresentIdKHR<'_>>(next)
            .map(|names| names.p_present_ids)
            .or_else(|| chained::<vk::PresentId2KHR<'_>>(next).map(|names| names.p_present_ids));
        let fences = chained::<vk::SwapchainPresentFenceInfoKHR<'_>>(next);
        let modes = chained::<vk::SwapchainPresentModeInfoKHR<'_>>(next);
        Given {
            fence: fences.map_or(vk::Fence::null(), |fences| {
                fences.p_fences.add(index).read()
            }),
            name: names
                .filter(|names| !names.is_null())
                .map(|names| names.add(index).read())
                .filter(|name| *name != 0),
            mode: modes.map(|modes| modes.p_present_modes.add(index).read()),
        }
    }
}

pub(crate) unsafe extern "C" fn present(
    queue: vk::Queue,
    asked: *const vk::PresentInfoKHR<'_>,
) -> vk::Result {
    let Some((_, family)) = of_queue(queue) else {
        return vk::Result::ERROR_DEVICE_LOST;
    };
    let asked = unsafe { &*asked };
    let list = |count: u32, all: *const vk::Semaphore| match count {
        0 => &[][..],
        count => unsafe { std::slice::from_raw_parts(all, count as usize) },
    };
    let mut waits = list(asked.wait_semaphore_count, asked.p_wait_semaphores);
    let mut whole = vk::Result::SUCCESS;
    for at in 0..asked.swapchain_count as usize {
        let (handle, index) = unsafe {
            (
                asked.p_swapchains.add(at).read(),
                asked.p_image_indices.add(at).read(),
            )
        };
        let given = unsafe { given(asked, at) };
        let result = find(handle)
            .ok_or(vk::Result::ERROR_SURFACE_LOST_KHR)
            .and_then(|swapchain| {
                let waits = std::mem::take(&mut waits);
                swapchain.present((queue, family), index as usize, waits, &given)?;
                Ok(if swapchain.fits()? {
                    vk::Result::SUCCESS
                } else {
                    vk::Result::SUBOPTIMAL_KHR
                })
            });
        let result = result.unwrap_or_else(|error| error);
        if !asked.p_results.is_null() {
            unsafe { asked.p_results.add(at).write(result) };
        }
        if whole == vk::Result::SUCCESS || result.as_raw() < 0 {
            whole = result;
        }
    }
    whole
}

pub(crate) unsafe extern "C" fn wait_for_present(
    _device: vk::Device,
    swapchain: vk::SwapchainKHR,
    name: u64,
    timeout: u64,
) -> vk::Result {
    let Some(swapchain) = find(swapchain) else {
        return vk::Result::ERROR_SURFACE_LOST_KHR;
    };
    let deadline = Instant::now() + Duration::from_nanos(timeout).min(FOREVER);
    swapchain.wait_for(name, deadline)
}

pub(crate) unsafe extern "C" fn wait_for_present_2(
    device: vk::Device,
    swapchain: vk::SwapchainKHR,
    asked: *const vk::PresentWait2InfoKHR<'_>,
) -> vk::Result {
    let asked = unsafe { &*asked };
    unsafe { wait_for_present(device, swapchain, asked.present_id, asked.timeout) }
}

pub(crate) unsafe extern "C" fn release_images(
    _device: vk::Device,
    asked: *const vk::ReleaseSwapchainImagesInfoKHR<'_>,
) -> vk::Result {
    let asked = unsafe { &*asked };
    let Some(swapchain) = find(asked.swapchain) else {
        return vk::Result::ERROR_SURFACE_LOST_KHR;
    };
    let mut state = swapchain.state.lock();
    for at in 0..asked.image_index_count as usize {
        let index = unsafe { asked.p_image_indices.add(at).read() };
        state.slots[index as usize].is_acquired = false;
    }
    drop(state);
    swapchain.returned.notify_all();
    vk::Result::SUCCESS
}

pub(crate) unsafe extern "C" fn describe_light(
    _device: vk::Device,
    count: u32,
    swapchains: *const vk::SwapchainKHR,
    light: *const vk::HdrMetadataEXT<'_>,
) {
    for at in 0..count as usize {
        let (swapchain, light) = unsafe { (swapchains.add(at).read(), &*light.add(at)) };
        if let Some(swapchain) = find(swapchain) {
            let mut state = swapchain.state.lock();
            if state.coloring.space == ColorSpace::Hdr10 {
                state.coloring.mastering = Some(mastering(light));
            }
        }
    }
}

fn mastering(light: &vk::HdrMetadataEXT<'_>) -> Mastering {
    const FIFTY_THOUSANDTHS: f32 = 50_000.0;
    const TEN_THOUSANDTHS: f32 = 10_000.0;
    let point = |point: vk::XYColorEXT| {
        [point.x, point.y].map(|value| (value * FIFTY_THOUSANDTHS).round() as u16)
    };
    Mastering {
        primaries: [
            point(light.display_primary_red),
            point(light.display_primary_green),
            point(light.display_primary_blue),
            point(light.white_point),
        ],
        brightest: light.max_luminance.round() as u32,
        darkest: (light.min_luminance * TEN_THOUSANDTHS).round() as u32,
        brightest_pixel: light.max_content_light_level.round() as u16,
        brightest_picture: light.max_frame_average_light_level.round() as u16,
    }
}
