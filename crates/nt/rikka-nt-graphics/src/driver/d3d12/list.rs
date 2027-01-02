use std::sync::Arc;
use std::sync::atomic::Ordering;

use rikka_nt_abi::Plain;
use rikka_nt_kernel::subsystem::{User, copy_in};
use rikka_sync::Mutex;
use rikka_vulkan::vk;
use smallvec::SmallVec;

use super::decoder::Order;
use super::descriptor::{DescriptorHeap, Kind, Place, index_of};
use super::device::Owner;
use super::heap::{Bytes, Contained, Resource, Texture};
use super::indirect::CommandSignature;
use super::parts::{CommandBuffers, Indices, Parts, Positions, Told};
use super::pipeline::Pipeline;
use super::query::QueryHeap;
use super::rays::Measures;
use super::root::RootSignature;
use super::tiles::{Copies, Corner, RegionSize};
use super::view::{Shown, TargetView};
use super::{addresses, states};
use crate::driver::cubin;
use crate::driver::fields::Handles;
use crate::driver::result;
use crate::driver::slot::Slot;
use crate::driver::solo::Solo;
use crate::driver::state::TARGETS;
use crate::gpu::generated::{Run, Sequence, Stored};
use crate::gpu::{
    self, Buffer, ClearValue, Device, EVERYTHING, Error, Format, HeapPlace, HeapRoom, Heaps,
    Layout, Slice, capture_counter, capture_range, full_area, halves, memory_copy, range,
    scratch_len,
};
use crate::kmt::structures;

pub(super) const VERTEX_BUFFERS: usize = 32;
const VIEWPORTS: usize = 16;
const SAMPLE_STEPS: i8 = 16;
const STREAMS: usize = 4;
const SCRATCH_ALIGNMENT: u64 = 256;
const ROOT_WORDS: usize = rikka_nt_shader::ROOT_WORDS as usize;
const _: () = assert!(ROOT_WORDS == u64::BITS as usize);

structures! {
    Placement {
        resource: u64,
        offset: u64,
    }
    PlacedLayout {
        kind: u32,
        padding: u32,
        layout: u64,
    }
    RowLayout {
        format: u32,
        width: u32,
        height: u32,
        depth: u32,
        physical: [u32; 3],
        row_len: u32,
        slice_len: u32,
    }
    Area {
        left: i32,
        top: i32,
        front: i32,
        right: i32,
        bottom: i32,
        back: i32,
    }
    IndexView {
        address: u64,
        len: u32,
        format: u32,
    }
    VertexView {
        address: u64,
        len: u32,
        stride: u32,
    }
    StreamView {
        address: u64,
        len: u64,
        filled: u64,
    }
    Reset {
        recorder: u64,
        number: u64,
        flags: u32,
        end: u32,
    }
    CreateList {
        kind: u32,
        queue_flags: u32,
        number: u64,
        flags: u32,
        mask: u32,
    }
    Immediate {
        to: u64,
        value: u32,
        end: u32,
    }
}

#[derive(Debug, Default)]
struct PoolState {
    raw: vk::CommandPool,
    made: Vec<vk::CommandBuffer>,
    used: usize,
}

#[derive(Debug)]
pub(super) struct CommandPool {
    families: Mutex<Vec<(u32, PoolState)>>,
    scratch: Mutex<Scratch>,
    own_scratch: Mutex<Scratch>,
    heaps: Mutex<Scratch>,
    measures: Mutex<Measures>,
}

#[derive(Debug)]
struct Scratch {
    usage: vk::BufferUsageFlags2,
    location: rikka_vulkan_memory::Placement,
    head: u64,
    blocks: Vec<Buffer>,
    current: usize,
    at: u64,
}

impl Scratch {
    fn new(usage: vk::BufferUsageFlags2, location: rikka_vulkan_memory::Placement) -> Self {
        Self {
            usage,
            location,
            head: 0,
            blocks: Vec::new(),
            current: 0,
            at: 0,
        }
    }

    fn of_heaps(reserve: u64) -> Self {
        Self {
            head: reserve.next_multiple_of(SCRATCH_ALIGNMENT),
            ..Self::new(Heaps::usage(), rikka_vulkan_memory::Placement::Upload)
        }
    }

    fn take(&mut self, device: &Device, len: u64) -> Result<Slice, Error> {
        const BLOCK_LEN: u64 = 1 << 20;
        let head = self.head;
        while self
            .blocks
            .get(self.current)
            .is_some_and(|block| self.at.max(head) + len > block.len)
        {
            self.current += 1;
            self.at = 0;
        }
        if self.current == self.blocks.len() {
            let block_len = (head + len).max(BLOCK_LEN);
            let block = Buffer::new(device, block_len, self.usage, self.location)?;
            self.blocks.push(block);
        }
        let at = self.at.max(head);
        self.at = (at + len).next_multiple_of(SCRATCH_ALIGNMENT);
        Ok(Slice::of(&self.blocks[self.current], at))
    }
}

impl CommandPool {
    fn new(device: &Device) -> Self {
        use rikka_vulkan_memory::Placement;
        let own = vk::BufferUsageFlags2::STORAGE_BUFFER
            | vk::BufferUsageFlags2::INDIRECT_BUFFER
            | vk::BufferUsageFlags2::TRANSFER_SRC
            | vk::BufferUsageFlags2::TRANSFER_DST
            | vk::BufferUsageFlags2::PREPROCESS_BUFFER_EXT.when(device.generated.is_some());
        let uploads = Scratch::new(vk::BufferUsageFlags2::TRANSFER_SRC, Placement::Upload);
        Self {
            families: Mutex::default(),
            scratch: Mutex::new(uploads),
            own_scratch: Mutex::new(Scratch::new(own, Placement::Device)),
            heaps: Mutex::new(Scratch::of_heaps(device.heaps.resource_reserve())),
            measures: Mutex::default(),
        }
    }

    fn scratch(&self, device: &Device, len: u64) -> Result<Slice, Error> {
        self.scratch.lock().take(device, len)
    }

    pub(super) fn measures(
        &self,
        device: &Device,
        kind: vk::QueryType,
        count: u32,
    ) -> Result<(vk::QueryPool, u32), Error> {
        self.measures.lock().take(device, kind, count)
    }

    pub(super) fn own_scratch(&self, device: &Device, len: u64) -> Result<Slice, Error> {
        self.own_scratch.lock().take(device, len)
    }

    pub(super) fn heap_room(&self, device: &Device, images: usize) -> Result<HeapRoom, Error> {
        let mut heaps = self.heaps.lock();
        let slice = heaps.take(device, device.heaps.len_of_images(images))?;
        let place = HeapPlace::of(&heaps.blocks[heaps.current], heaps.head);
        Ok(HeapRoom { place, slice })
    }

    pub(super) fn take(&self, device: &Device, family: u32) -> Result<vk::CommandBuffer, Error> {
        let mut families = self.families.lock();
        let index = match families.iter().position(|(known, _)| *known == family) {
            Some(index) => index,
            None => {
                let information = vk::CommandPoolCreateInfo::default().queue_family_index(family);
                let raw = unsafe { device.raw.create_command_pool(&information)? };
                let state = PoolState {
                    raw,
                    ..PoolState::default()
                };
                families.push((family, state));
                families.len() - 1
            }
        };
        let state = &mut families[index].1;
        if state.used == state.made.len() {
            let information = vk::CommandBufferAllocateInfo::default()
                .command_pool(state.raw)
                .command_buffer_count(1);
            let made = unsafe { device.raw.allocate_command_buffers(&information)? };
            state.made.extend(made);
        }
        state.used += 1;
        Ok(state.made[state.used - 1])
    }

    fn reset(&self, device: &Device) -> Result<(), Error> {
        for (_, state) in &mut *self.families.lock() {
            let flags = vk::CommandPoolResetFlags::empty();
            unsafe { device.raw.reset_command_pool(state.raw, flags)? };
            state.used = 0;
        }
        for scratch in [&self.scratch, &self.own_scratch, &self.heaps] {
            let mut scratch = scratch.lock();
            (scratch.current, scratch.at) = (0, 0);
        }
        self.measures.lock().reset();
        Ok(())
    }
}

#[derive(Debug, Default)]
pub(super) struct Recorder {
    pool: Mutex<Option<&'static CommandPool>>,
}

type Step = Box<dyn Fn(&mut Recording) -> Result<(), Error> + Send + Sync>;

#[derive(Debug)]
struct Arguments {
    words: [u32; ROOT_WORDS],
    changed: u64,
    root: Option<&'static RootSignature>,
}

impl Default for Arguments {
    fn default() -> Self {
        Self {
            words: [0; ROOT_WORDS],
            changed: 0,
            root: None,
        }
    }
}

impl Arguments {
    fn forget(&mut self) {
        self.changed = u64::MAX;
    }

    fn change(&mut self, at: usize, words: &[u32]) {
        let end = at + words.len();
        let Some(to) = self.words.get_mut(at..end) else {
            return;
        };
        if *to != *words {
            to.copy_from_slice(words);
            self.changed |= u64::MAX >> (ROOT_WORDS - words.len()) << at;
        }
    }

    fn take_changed(&mut self, len: u32) -> u64 {
        let used = u64::MAX.checked_shr(u64::BITS - len).unwrap_or_default();
        std::mem::take(&mut self.changed) & used
    }
}

impl Default for PipelineState {
    fn default() -> Self {
        Self {
            bound: None,
            is_dirty: true,
        }
    }
}

#[derive(Debug)]
struct PipelineState {
    bound: Option<&'static Pipeline>,
    is_dirty: bool,
}

#[derive(Clone, Copy)]
struct Clear {
    target: TargetView,
    value: vk::ClearValue,
    aspects: vk::ImageAspectFlags,
}

#[derive(Clone, Copy, Debug, Default)]
struct Stream {
    address: u64,
    len: u64,
    counter: u64,
}

pub(super) struct Recording {
    pub(super) device: &'static Device,
    pub(super) commands: vk::CommandBuffer,
    pub(super) pool: &'static CommandPool,
    pub(super) parts: Parts,
    pub(super) told: Told,
    graphics: Arguments,
    compute: Arguments,
    pipeline: PipelineState,
    resources: Option<&'static DescriptorHeap>,
    samplers: Option<&'static DescriptorHeap>,
    is_heap_dirty: bool,
    words_of_compute: Option<bool>,
    targets: [Option<TargetView>; TARGETS],
    target_count: usize,
    depth: Option<TargetView>,
    is_drawing: bool,
    is_capturing: bool,
    clears: Vec<Clear>,
    ordered: Option<vk::MemoryBarrier2<'static>>,
    streams: [Stream; STREAMS],
    stream_count: usize,
    topology: vk::PrimitiveTopology,
    is_strip: bool,
    predicate: Option<(u64, vk::ConditionalRenderingFlagsEXT)>,
    rates: Option<vk::ImageView>,
    pub(super) orders: Vec<Arc<Order>>,
}

#[derive(Debug)]
pub(super) struct List {
    device: &'static Device,
    family: u32,
    is_bundle: bool,
    state: Solo<State>,
}

#[derive(Default)]
struct State {
    recording: Option<Box<Recording>>,
    steps: Vec<Step>,
}

pub(super) type ListSlot = Slot<List>;

impl List {
    pub(super) fn orders(&self) -> Vec<Arc<Order>> {
        self.state.seen(|state| {
            let recording = state.recording.as_ref();
            recording.map_or_else(Vec::new, |recording| recording.orders.clone())
        })
    }

    pub(super) fn commands(&self) -> CommandBuffers {
        self.state.seen(|state| {
            let recording = state.recording.as_ref();
            recording.map_or_else(CommandBuffers::new, |recording| recording.buffers().into())
        })
    }
}

#[inline(always)]
pub(super) fn record<W>(list: ListSlot, work: W)
where
    W: Fn(&mut Recording) -> Result<(), Error> + Send + Sync + 'static,
{
    let Some(list) = list.get() else {
        return;
    };
    list.state.with(|state| {
        if list.is_bundle {
            state.steps.push(Box::new(work));
        } else if let Some(recording) = &mut state.recording
            && let Err(error) = work(recording)
        {
            tracing::error!("failed to record command: {error}");
        }
    });
}

impl Recording {
    pub(super) fn new(
        device: &'static Device,
        commands: vk::CommandBuffer,
        pool: &'static CommandPool,
        parts: Parts,
    ) -> Self {
        Self {
            device,
            commands,
            pool,
            parts,
            told: Told::default(),
            graphics: Arguments::default(),
            compute: Arguments::default(),
            pipeline: PipelineState::default(),
            resources: None,
            samplers: None,
            is_heap_dirty: true,
            words_of_compute: None,
            targets: [None; TARGETS],
            target_count: 0,
            depth: None,
            is_drawing: false,
            is_capturing: false,
            clears: Vec::new(),
            ordered: None,
            streams: [Stream::default(); STREAMS],
            stream_count: 0,
            topology: vk::PrimitiveTopology::TRIANGLE_LIST,
            is_strip: false,
            predicate: None,
            rates: None,
            orders: Vec::new(),
        }
    }

    fn arguments(&mut self, is_compute: bool) -> &mut Arguments {
        if is_compute {
            &mut self.compute
        } else {
            &mut self.graphics
        }
    }

    fn bias_depth(&mut self, values: [f32; 3]) {
        self.told.depth_bias = values;
        self.tell_depth_bias();
    }

    pub(super) fn tell_depth_bias(&self) {
        let format = self
            .pipeline
            .bound
            .and_then(|pipeline| pipeline.depth_format);
        self.device
            .bias_depth(self.commands, format, self.told.depth_bias);
    }

    fn blend_with(&mut self, factor: [f32; 4]) {
        self.told.blend_factor = factor;
        unsafe {
            self.device
                .raw
                .cmd_set_blend_constants(self.commands, &factor);
        }
    }

    fn order(&mut self, barrier: vk::MemoryBarrier2<'static>) {
        if self.is_drawing || !self.clears.is_empty() {
            self.stop_drawing();
        }
        let ordered = self.ordered.get_or_insert_default();
        ordered.src_stage_mask |= barrier.src_stage_mask;
        ordered.src_access_mask |= barrier.src_access_mask;
        ordered.dst_stage_mask |= barrier.dst_stage_mask;
        ordered.dst_access_mask |= barrier.dst_access_mask;
        if states::shows_arguments(&barrier) {
            self.note_new_arguments();
        }
    }

    pub(super) fn barrier(&mut self, barrier: vk::MemoryBarrier2<'static>) {
        self.stop_drawing();
        self.record_barrier(barrier);
    }

    fn settle_order(&mut self) {
        if let Some(ordered) = self.ordered.take() {
            self.record_barrier(ordered);
        }
    }

    fn record_barrier(&self, barrier: vk::MemoryBarrier2<'static>) {
        self.device.put_barrier(self.commands, barrier);
    }

    pub(super) fn stop_drawing(&mut self) {
        self.end_drawing();
        self.settle_order();
        for clear in std::mem::take(&mut self.clears) {
            self.clear_alone(&clear, None);
        }
    }

    fn end_drawing(&mut self) {
        self.end_capture();
        if std::mem::take(&mut self.is_drawing) {
            unsafe { self.device.raw.cmd_end_rendering(self.commands) };
        }
    }

    fn clear_alone(&mut self, clear: &Clear, areas: Option<&[vk::Rect2D]>) {
        let raw = &self.device.raw;
        let whole = if areas.is_none() { Some(clear) } else { None };
        let targets = [attachment(&clear.target, whole)];
        let mut rendering = vk::RenderingInfo::default()
            .render_area(full_area(clear.target.extent))
            .layer_count(clear.target.layer_count);
        if clear.aspects.contains(vk::ImageAspectFlags::COLOR) {
            rendering = rendering.color_attachments(&targets);
        }
        if clear.aspects.contains(vk::ImageAspectFlags::DEPTH) {
            rendering = rendering.depth_attachment(&targets[0]);
        }
        if clear.aspects.contains(vk::ImageAspectFlags::STENCIL) {
            rendering = rendering.stencil_attachment(&targets[0]);
        }
        unsafe { raw.cmd_begin_rendering(self.commands, &rendering) };
        if let Some(areas) = areas {
            let attachments = [vk::ClearAttachment {
                aspect_mask: clear.aspects,
                color_attachment: 0,
                clear_value: clear.value,
            }];
            let areas: Vec<_> = areas
                .iter()
                .map(|area| vk::ClearRect {
                    rect: *area,
                    base_array_layer: 0,
                    layer_count: clear.target.layer_count,
                })
                .collect();
            unsafe { raw.cmd_clear_attachments(self.commands, &attachments, &areas) };
        }
        unsafe { raw.cmd_end_rendering(self.commands) };
    }

    fn clear(&mut self, clear: Clear, areas: &[vk::Rect2D]) {
        let is_same = |target: &TargetView| target.view == clear.target.view;
        let index = self.targets[..self.target_count]
            .iter()
            .position(|target| target.as_ref().is_some_and(is_same));
        let is_attached = index.is_some() || self.depth.as_ref().is_some_and(is_same);
        if self.is_drawing && is_attached {
            let attachments = [vk::ClearAttachment {
                aspect_mask: clear.aspects,
                color_attachment: index.unwrap_or_default() as u32,
                clear_value: clear.value,
            }];
            let whole = [full_area(clear.target.extent)];
            let areas = if areas.is_empty() { &whole } else { areas };
            let areas: Vec<_> = areas
                .iter()
                .map(|area| vk::ClearRect {
                    rect: *area,
                    base_array_layer: 0,
                    layer_count: clear.target.layer_count,
                })
                .collect();
            unsafe {
                self.device
                    .raw
                    .cmd_clear_attachments(self.commands, &attachments, &areas);
            }
            return;
        }
        if !areas.is_empty() {
            self.stop_drawing();
            self.clear_alone(&clear, Some(areas));
            return;
        }
        self.end_drawing();
        self.clears.retain(|other| {
            other.target.view != clear.target.view || !clear.aspects.contains(other.aspects)
        });
        self.clears.push(clear);
    }

    fn take_clear(&mut self, view: vk::ImageView, aspect: vk::ImageAspectFlags) -> Option<Clear> {
        let index = self
            .clears
            .iter()
            .position(|clear| clear.target.view == view && clear.aspects.contains(aspect))?;
        let clear = self.clears[index];
        let rest = clear.aspects & !aspect;
        if rest.is_empty() {
            self.clears.remove(index);
        } else {
            self.clears[index].aspects = rest;
        }
        Some(clear)
    }

    fn begin_drawing(&mut self) {
        self.settle_order();
        let attached: SmallVec<[TargetView; TARGETS + 1]> = self.targets[..self.target_count]
            .iter()
            .flatten()
            .copied()
            .chain(self.depth)
            .collect();
        let is_foreign = |clear: &Clear| {
            !attached
                .iter()
                .any(|target| target.view == clear.target.view)
        };
        if self.clears.iter().any(is_foreign) {
            self.stop_drawing();
        }
        const LARGEST: u32 = 16384;
        let mut extent = vk::Extent2D {
            width: LARGEST,
            height: LARGEST,
        };
        let mut layers = u32::MAX;
        for target in &attached {
            extent.width = extent.width.min(target.extent.width);
            extent.height = extent.height.min(target.extent.height);
            layers = layers.min(target.layer_count);
        }
        if attached.is_empty() {
            layers = 1;
        }
        let targets = self.targets;
        let mut colors = SmallVec::<[_; TARGETS]>::new();
        for target in &targets[..self.target_count] {
            colors.push(match target {
                Some(target) => {
                    let clear = self.take_clear(target.view, vk::ImageAspectFlags::COLOR);
                    attachment(target, clear.as_ref())
                }
                None => vk::RenderingAttachmentInfo::default(),
            });
        }
        let mut rendering = vk::RenderingInfo::default()
            .render_area(full_area(extent))
            .layer_count(layers)
            .color_attachments(&colors);
        let mut depths = [vk::RenderingAttachmentInfo::default(); 2];
        if let Some(depth) = self.depth {
            for (slot, aspect) in depths
                .iter_mut()
                .zip([vk::ImageAspectFlags::DEPTH, vk::ImageAspectFlags::STENCIL])
            {
                if depth.aspects.contains(aspect) {
                    let clear = self.take_clear(depth.view, aspect);
                    *slot = attachment(&depth, clear.as_ref());
                }
            }
            rendering = rendering
                .depth_attachment(&depths[0])
                .stencil_attachment(&depths[1]);
        }
        let mut rates = vk::RenderingFragmentShadingRateAttachmentInfoKHR::default();
        if let Some(view) = self.rates {
            let tile = self.device.abilities.rate_tile;
            rates = rates
                .image_view(view)
                .image_layout(vk::ImageLayout::GENERAL)
                .shading_rate_attachment_texel_size(vk::Extent2D {
                    width: tile,
                    height: tile,
                });
            rendering = rendering.push_next(&mut rates);
        }
        unsafe {
            self.device
                .raw
                .cmd_begin_rendering(self.commands, &rendering);
        }
        self.is_drawing = true;
    }

    fn settle(&mut self, point: vk::PipelineBindPoint) -> bool {
        let is_compute = point != vk::PipelineBindPoint::GRAPHICS;
        let raw = &self.device.raw;
        let Some(pipeline) = self
            .pipeline
            .bound
            .filter(|pipeline| pipeline.point == point)
        else {
            return false;
        };
        let commands = self.commands;
        if std::mem::take(&mut self.pipeline.is_dirty) {
            unsafe {
                raw.cmd_bind_pipeline(commands, point, pipeline.raw);
                if let (Some(stack), Some(rays)) = (&pipeline.stack, self.device.rays()) {
                    let len = stack.load(Ordering::Relaxed);
                    rays.cmd_set_ray_tracing_pipeline_stack_size(commands, len);
                }
                if pipeline.has_vertices {
                    raw.cmd_set_primitive_restart_enable(
                        commands,
                        pipeline.cuts_strips && self.is_strip,
                    );
                    raw.cmd_set_primitive_topology(commands, self.topology);
                }
            }
        }
        if std::mem::take(&mut self.is_heap_dirty) {
            self.use_heaps();
        }
        if self.words_of_compute.replace(is_compute) == Some(!is_compute) {
            self.arguments(is_compute).forget();
        }
        let Some(root) = self.arguments(is_compute).root else {
            return true;
        };
        self.push_words(is_compute, root);
        true
    }

    fn use_heaps(&self) {
        for (kind, heap) in [
            (gpu::Heap::Resources, self.resources),
            (gpu::Heap::Samplers, self.samplers),
        ] {
            let place = heap.map(DescriptorHeap::place);
            self.device
                .heaps
                .bind(self.device, self.commands, kind, place);
        }
    }

    fn push_words(&mut self, is_compute: bool, root: &RootSignature) {
        let (device, commands) = (self.device, self.commands);
        let arguments = self.arguments(is_compute);
        let changed = arguments.take_changed(root.len);
        if changed == 0 {
            return;
        }
        let first = changed.trailing_zeros() as usize;
        let end = (u64::BITS - changed.leading_zeros()) as usize;
        let words = &arguments.words[first..end];
        device.heaps.push(commands, first, words);
    }

    fn prepare_draw(&mut self) -> bool {
        if !self.settle(vk::PipelineBindPoint::GRAPHICS) {
            return false;
        }
        if !self.is_drawing {
            self.begin_drawing();
        }
        let captures = self
            .pipeline
            .bound
            .is_some_and(|pipeline| pipeline.has_captures);
        if captures && !self.is_capturing && self.stream_count > 0 {
            self.begin_capture();
        }
        true
    }

    fn begin_capture(&mut self) {
        let bound = &self.streams[..self.stream_count];
        let buffers: SmallVec<[_; STREAMS]> = bound
            .iter()
            .map(|stream| capture_range(stream.address, stream.len))
            .collect();
        let counters: SmallVec<[_; STREAMS]> = bound
            .iter()
            .map(|stream| capture_counter(stream.counter))
            .collect();
        let raw = &self.device.raw;
        unsafe {
            raw.cmd_bind_transform_feedback_buffers2(self.commands, 0, &buffers);
            raw.cmd_begin_transform_feedback2(self.commands, 0, &counters);
        }
        self.is_capturing = true;
    }

    fn end_capture(&mut self) {
        if !std::mem::take(&mut self.is_capturing) {
            return;
        }
        let bound = &self.streams[..self.stream_count];
        let counters: SmallVec<[_; STREAMS]> = bound
            .iter()
            .map(|stream| capture_counter(stream.counter))
            .collect();
        unsafe {
            self.device
                .raw
                .cmd_end_transform_feedback2(self.commands, 0, &counters);
        }
    }

    fn if_wanted(&self, record: impl FnOnce(&rikka_vulkan::Device, vk::CommandBuffer)) {
        if let Some((address, flags)) = self.predicate {
            self.device.begin_condition(self.commands, address, flags);
        }
        record(&self.device.raw, self.commands);
        if self.predicate.is_some() {
            unsafe { self.device.raw.cmd_end_conditional_rendering(self.commands) };
        }
    }

    pub(super) fn draw(&mut self, record: impl FnOnce(&rikka_vulkan::Device, vk::CommandBuffer)) {
        if self.prepare_draw() {
            self.if_wanted(record);
        }
    }

    pub(super) fn dispatch(
        &mut self,
        record: impl FnOnce(&rikka_vulkan::Device, vk::CommandBuffer),
    ) {
        self.stop_drawing();
        if self.settle(vk::PipelineBindPoint::COMPUTE) {
            self.if_wanted(record);
        }
    }

    pub(super) fn trace(&mut self, record: impl FnOnce(&rikka_vulkan::Device, vk::CommandBuffer)) {
        self.stop_drawing();
        if self.settle(vk::PipelineBindPoint::RAY_TRACING_KHR)
            && let Some(rays) = self.device.rays()
        {
            record(rays, self.commands);
        }
    }

    pub(super) fn bind(&mut self, pipeline: Option<&'static Pipeline>) {
        self.end_capture();
        self.pipeline = PipelineState {
            bound: pipeline,
            is_dirty: true,
        };
        if let Some(pipeline) = pipeline
            && pipeline.point == vk::PipelineBindPoint::GRAPHICS
        {
            self.bias_depth(pipeline.depth_bias);
        }
    }

    pub(super) fn run_sequence(
        &mut self,
        sequence: &'static Sequence,
        stored: &Stored,
        point: vk::PipelineBindPoint,
    ) -> Result<(), Error> {
        let is_compute = point != vk::PipelineBindPoint::GRAPHICS;
        let (Some(generated), Some(pipeline)) = (&self.device.generated, self.pipeline.bound)
        else {
            return Ok(());
        };
        let ahead = self.ahead()?;
        let is_ready = if is_compute {
            self.stop_drawing();
            self.settle(point)
        } else {
            self.prepare_draw()
        };
        if !is_ready {
            return Ok(());
        }
        let len = generated.scratch_len(sequence, pipeline.raw, stored.most, ahead.is_some());
        let scratch = self.pool.own_scratch(self.device, len)?;
        let run = Run {
            sequence,
            pipeline: pipeline.raw,
            stored: *stored,
            scratch: (scratch.address, len),
        };
        if let Some(ahead) = ahead {
            generated.work_out(ahead, &run, self.commands);
        }
        self.if_wanted(|_, commands| generated.execute(commands, &run, ahead.is_some()));
        self.arguments(is_compute).forget();
        self.pipeline.is_dirty = true;
        Ok(())
    }

    pub(super) fn restore_compute(&mut self) {
        self.compute.forget();
        self.graphics.forget();
        if !self.is_graphics() {
            self.pipeline.is_dirty = true;
        }
    }

    pub(super) fn set_words(&mut self, is_compute: bool, at: usize, words: &[u32]) {
        self.arguments(is_compute).change(at, words);
    }

    pub(super) fn argument(&mut self, is_compute: bool, parameter: u32) -> Option<usize> {
        let root = self.arguments(is_compute).root?;
        Some(root.arguments.get(parameter as usize)?.at as usize)
    }

    fn is_graphics(&self) -> bool {
        self.pipeline
            .bound
            .is_some_and(|pipeline| pipeline.point == vk::PipelineBindPoint::GRAPHICS)
    }

    pub(super) fn forget_bindings(&mut self) {
        self.pipeline.is_dirty = true;
        self.is_heap_dirty = true;
        self.graphics.forget();
        self.compute.forget();
    }
}

fn attachment(target: &TargetView, clear: Option<&Clear>) -> vk::RenderingAttachmentInfo<'static> {
    let attachment = vk::RenderingAttachmentInfo::default()
        .image_view(target.view)
        .image_layout(vk::ImageLayout::GENERAL)
        .store_op(vk::AttachmentStoreOp::STORE);
    match clear {
        Some(clear) => attachment
            .load_op(vk::AttachmentLoadOp::CLEAR)
            .clear_value(clear.value),
        None => attachment.load_op(vk::AttachmentLoadOp::LOAD),
    }
}

fn family_of(device: &Device, queue_flags: u32) -> u32 {
    device.queue(super::queue::work_of(queue_flags)).family
}

pub(super) fn create_pool(owner: Owner, _request: u64, slot: Slot<CommandPool>) -> u32 {
    let Some(state) = owner.get() else {
        return result::FAILED;
    };
    result::of(slot.put(Some(Box::new(CommandPool::new(state.gpu)))))
}

pub(super) fn destroy_pool(owner: Owner, slot: Slot<CommandPool>) {
    if let (Some(state), Some(pool)) = (owner.get(), slot.take()) {
        for (_, family) in pool.families.into_inner() {
            unsafe { state.gpu.raw.destroy_command_pool(family.raw) };
        }
        pool.measures.into_inner().destroy(state.gpu);
        let scratches = [pool.scratch, pool.own_scratch, pool.heaps].map(Mutex::into_inner);
        for block in scratches.into_iter().flat_map(|scratch| scratch.blocks) {
            block.destroy(state.gpu);
        }
    }
}

pub(super) fn reset_pool(owner: Owner, slot: Slot<CommandPool>) -> u32 {
    let (Some(state), Some(pool)) = (owner.get(), slot.get()) else {
        return result::FAILED;
    };
    result::made(pool.reset(state.gpu))
}

pub(super) fn create_recorder(_owner: Owner, _request: u64, slot: Slot<Recorder>) -> u32 {
    result::of(slot.put(Some(Box::default())))
}

pub(super) fn destroy_recorder(_owner: Owner, slot: Slot<Recorder>) {
    slot.take();
}

pub(super) fn set_recorder_pool(_owner: Owner, slot: Slot<Recorder>, pool: Slot<CommandPool>) {
    if let Some(recorder) = slot.get() {
        *recorder.pool.lock() = pool.get();
    }
}

pub(super) fn create(owner: Owner, request: User<CreateList>, slot: ListSlot, runtime: u64) -> u32 {
    const BUNDLE: u32 = 1;
    let (Some(state), Ok(asked)) = (owner.get(), request.read()) else {
        return result::FAILED;
    };
    let list = List {
        device: state.gpu,
        family: family_of(state.gpu, asked.queue_flags),
        is_bundle: asked.kind == BUNDLE,
        state: Solo::default(),
    };
    result::of(
        slot.put(Some(Box::new(list)))
            .and_then(|()| state.name_table(runtime, asked.queue_flags)),
    )
}

pub(super) fn destroy(_owner: Owner, slot: ListSlot) {
    slot.take();
}

pub(super) fn reset(slot: ListSlot, request: User<Reset>) {
    let begin = || -> Result<(), Error> {
        use rikka_nt_kernel::subsystem::Argument as _;
        let list = slot.get().ok_or(Error::NoGpu)?;
        list.state.with(|state| *state = State::default());
        if list.is_bundle {
            return Ok(());
        }
        let asked = request.read()?;
        let recorder = Slot::<Recorder>::from_raw(asked.recorder).get();
        let recorder = recorder.ok_or(Error::NoGpu)?;
        let pool = recorder.pool.lock().ok_or(Error::NoGpu)?;
        let recording = Recording::begin(list.device, pool, list.family)?;
        list.state
            .with(|state| state.recording = Some(Box::new(recording)));
        Ok(())
    };
    if let Err(error) = begin() {
        tracing::error!("failed to begin command list: {error}");
    }
}

pub(super) fn close(slot: ListSlot) {
    if slot.get().is_some_and(|list| !list.is_bundle) {
        record(slot, Recording::close_part);
    }
}

pub(super) fn run_bundle(slot: ListSlot, bundle: ListSlot) {
    let Some(bundle) = bundle.get() else {
        return;
    };
    record(slot, move |recording| {
        bundle
            .state
            .seen(|state| state.steps.iter().try_for_each(|step| step(recording)))
    });
}

pub(super) fn draw(slot: ListSlot, count: u32, instances: u32, first: u32, first_instance: u32) {
    record(slot, move |recording| {
        recording.draw(|raw, commands| unsafe {
            raw.cmd_draw(commands, count, instances, first, first_instance);
        });
        Ok(())
    });
}

pub(super) fn draw_indexed(
    slot: ListSlot,
    count: u32,
    instances: u32,
    first: u32,
    base: i32,
    first_instance: u32,
) {
    record(slot, move |recording| {
        recording.draw(|raw, commands| unsafe {
            raw.cmd_draw_indexed(commands, count, instances, first, base, first_instance);
        });
        Ok(())
    });
}

pub(super) fn dispatch(slot: ListSlot, x: u32, y: u32, z: u32) {
    if x == 0
        && let Some(launches) = cubin::take(y, z)
    {
        return record(slot, move |recording| {
            recording.stop_drawing();
            launches.record(recording.device, recording.commands);
            recording.restore_compute();
            recording.is_heap_dirty = true;
            Ok(())
        });
    }
    record(slot, move |recording| {
        recording.dispatch(|raw, commands| unsafe { raw.cmd_dispatch(commands, x, y, z) });
        Ok(())
    });
}

pub(super) fn dispatch_meshes(slot: ListSlot, x: u32, y: u32, z: u32) {
    record(slot, move |recording| {
        if !recording.device.abilities.has_meshes {
            return Ok(());
        }
        let meshes = &recording.device.raw;
        recording.draw(|_, commands| unsafe {
            meshes.cmd_draw_mesh_tasks(commands, x, y, z);
        });
        Ok(())
    });
}

pub(super) fn set_rate(slot: ListSlot, rate: u32, combiners: User<[u32; 2]>) {
    let combiners = combiners
        .given()
        .and_then(|combiners| combiners.read().ok())
        .unwrap_or_default();
    record(slot, move |recording| {
        recording.told.rate = (rate, combiners);
        recording.tell_rate();
        Ok(())
    });
}

pub(super) fn set_rate_image(slot: ListSlot, resource: u64) {
    let resource = super::descriptor::resource_of(resource);
    record(slot, move |recording| {
        let texture = resource.and_then(Resource::texture);
        let view = texture.map(|texture| super::view::rates(recording.device, texture));
        let view = view.transpose()?;
        if recording.rates != view {
            recording.stop_drawing();
            recording.rates = view;
        }
        Ok(())
    });
}

pub(super) fn execute_indirect(
    slot: ListSlot,
    signature: Slot<CommandSignature>,
    most: u32,
    arguments: User<Placement>,
    count: User<Placement>,
) {
    let placed = |placement: User<Placement>| {
        let (resource, offset) = resource_at(placement)?;
        Some(resource.bytes()?.address + offset)
    };
    let (Some(signature), Some(arguments)) = (signature.get(), placed(arguments)) else {
        return;
    };
    let count = placed(count);
    if most > 0 {
        record(slot, move |recording| {
            signature.run(recording, most, arguments, count)
        });
    }
}

fn read_array<T: Plain, const N: usize>(from: User<T>, count: usize) -> SmallVec<[T; N]> {
    let mut values = SmallVec::<[T; N]>::with_capacity(count);
    if count == 0 || from.is_null() {
        return values;
    }
    let bytes = unsafe {
        std::ptr::write_bytes(values.as_mut_ptr(), 0, count);
        std::slice::from_raw_parts_mut(values.as_mut_ptr().cast::<u8>(), count * size_of::<T>())
    };
    if copy_in(from.address(), bytes).is_ok() {
        unsafe { values.set_len(count) };
    }
    values
}

type Areas = SmallVec<[vk::Rect2D; 1]>;

fn areas_of(count: u32, areas: User<[i32; 4]>) -> Areas {
    read_array::<_, 1>(areas, count as usize)
        .into_iter()
        .map(crate::driver::area_of)
        .collect()
}

pub(super) fn clear_target(
    slot: ListSlot,
    handle: u64,
    color: User<[f32; 4]>,
    count: u32,
    areas: User<[i32; 4]>,
) {
    let (Some(target), Ok(color)) = (Place::of(handle).and_then(Place::target), color.read())
    else {
        return;
    };
    let areas = areas_of(count, areas);
    let clear = Clear {
        target,
        value: vk::ClearValue {
            color: target.numbers.clear_color(color),
        },
        aspects: vk::ImageAspectFlags::COLOR,
    };
    record(slot, move |recording| {
        recording.clear(clear, &areas);
        Ok(())
    });
}

pub(super) fn clear_depth(
    slot: ListSlot,
    handle: u64,
    flags: u32,
    depth: u32,
    stencil: u32,
    count: u32,
    areas: User<[i32; 4]>,
) {
    const DEPTH: u32 = 1;
    const STENCIL: u32 = 2;
    let Some(target) = Place::of(handle).and_then(Place::target) else {
        return;
    };
    let mut aspects = vk::ImageAspectFlags::empty();
    if flags & DEPTH != 0 {
        aspects |= vk::ImageAspectFlags::DEPTH;
    }
    if flags & STENCIL != 0 {
        aspects |= vk::ImageAspectFlags::STENCIL;
    }
    let aspects = aspects & target.aspects;
    if aspects.is_empty() {
        return;
    }
    let areas = areas_of(count, areas);
    let clear = Clear {
        target,
        value: vk::ClearValue {
            depth_stencil: vk::ClearDepthStencilValue {
                depth: f32::from_bits(depth).clamp(0.0, 1.0),
                stencil: stencil & 0xff,
            },
        },
        aspects,
    };
    record(slot, move |recording| {
        recording.clear(clear, &areas);
        Ok(())
    });
}

pub(super) fn clear_unordered_view<const IN_BITS: bool>(
    slot: ListSlot,
    _handle: u64,
    handle: u64,
    _resource: u64,
    words: User<[u32; 4]>,
    count: u32,
    areas: User<[i32; 4]>,
) {
    let (Some(shown), Ok(words)) = (Place::of(handle).and_then(Place::shown), words.read()) else {
        return;
    };
    let areas = areas_of(count, areas);
    let value = if IN_BITS {
        ClearValue::Bits(words)
    } else {
        ClearValue::Numbers(words.map(f32::from_bits))
    };
    record(slot, move |recording| {
        recording.stop_drawing();
        let (device, commands) = (recording.device, recording.commands);
        let scratch = |len| recording.pool.scratch(device, len);
        match shown {
            Shown::Bytes {
                address,
                len,
                format,
            } => value
                .texel(format)
                .fill_buffer(device, commands, (address, len), scratch)?,
            Shown::Feedback(part) => {
                let nothing = ClearValue::Bits([0; 4]).texel(vk::Format::R32_UINT);
                nothing.fill_image(device, commands, &part, &[], scratch)?;
            }
            Shown::Image { part, format } => {
                let texel = value.texel(format);
                texel.fill_image(device, commands, &part, &areas, scratch)?;
            }
        }
        recording.barrier(EVERYTHING);
        Ok(())
    });
}

pub(super) fn discard(_slot: ListSlot, _resource: u64, _request: u64) {}

pub(super) fn set_topology(slot: ListSlot, topology: u32) {
    let (topology, _) = crate::driver::state::topology(topology);
    let is_strip = matches!(
        topology,
        vk::PrimitiveTopology::LINE_STRIP
            | vk::PrimitiveTopology::TRIANGLE_STRIP
            | vk::PrimitiveTopology::LINE_STRIP_WITH_ADJACENCY
            | vk::PrimitiveTopology::TRIANGLE_STRIP_WITH_ADJACENCY
    );
    record(slot, move |recording| {
        recording.topology = topology;
        recording.is_strip = is_strip;
        recording.pipeline.is_dirty = true;
        Ok(())
    });
}

pub(super) fn set_viewports(slot: ListSlot, count: u32, viewports: User<[f32; 6]>) {
    let viewports: SmallVec<[_; 1]> = read_array::<_, 1>(viewports, VIEWPORTS.min(count as usize))
        .into_iter()
        .map(crate::driver::viewport_of)
        .collect();
    if viewports.is_empty() {
        return;
    }
    record(slot, move |recording| {
        unsafe {
            recording
                .device
                .raw
                .cmd_set_viewport_with_count(recording.commands, &viewports);
        }
        recording.told.viewports.clone_from(&viewports);
        Ok(())
    });
}

pub(super) fn set_scissors(slot: ListSlot, count: u32, areas: User<[i32; 4]>) {
    let areas = areas_of(count.min(VIEWPORTS as u32), areas);
    if areas.is_empty() {
        return;
    }
    record(slot, move |recording| {
        unsafe {
            recording
                .device
                .raw
                .cmd_set_scissor_with_count(recording.commands, &areas);
        }
        recording.told.scissors.clone_from(&areas);
        Ok(())
    });
}

pub(super) fn set_blend_factor(slot: ListSlot, factor: User<[f32; 4]>) {
    let factor = factor
        .given()
        .and_then(|factor| factor.read().ok())
        .unwrap_or([1.0; 4]);
    record(slot, move |recording| {
        recording.blend_with(factor);
        Ok(())
    });
}

pub(super) fn set_alpha_factor(slot: ListSlot, alpha: u32) {
    record(slot, move |recording| {
        let [red, green, blue, _] = recording.told.blend_factor;
        recording.blend_with([red, green, blue, f32::from_bits(alpha)]);
        Ok(())
    });
}

fn set_stencil(slot: ListSlot, front: u32, back: u32) {
    record(slot, move |recording| {
        let (raw, commands) = (&recording.device.raw, recording.commands);
        unsafe {
            raw.cmd_set_stencil_reference(commands, vk::StencilFaceFlags::FRONT, front);
            raw.cmd_set_stencil_reference(commands, vk::StencilFaceFlags::BACK, back);
        }
        recording.told.stencil = [front, back];
        Ok(())
    });
}

pub(super) fn set_stencil_reference(slot: ListSlot, reference: u32) {
    set_stencil(slot, reference, reference);
}

pub(super) fn set_stencil_references(slot: ListSlot, front: u32, back: u32) {
    set_stencil(slot, front, back);
}

pub(super) fn set_depth_bounds(slot: ListSlot, low: u32, high: u32) {
    let (low, high) = (f32::from_bits(low), f32::from_bits(high));
    record(slot, move |recording| {
        unsafe {
            recording
                .device
                .raw
                .cmd_set_depth_bounds(recording.commands, low, high);
        }
        recording.told.depth_bounds = [low, high];
        Ok(())
    });
}

pub(super) fn set_positions(slot: ListSlot, samples: u32, pixels: u32, positions: User<[i8; 2]>) {
    let grid = if pixels == 4 { 2 } else { 1 };
    let count = (samples * pixels) as usize;
    let place = |[x, y]: [i8; 2]| {
        let [x, y] =
            [x, y].map(|side| f32::from(side + SAMPLE_STEPS / 2) / f32::from(SAMPLE_STEPS));
        vk::SampleLocationEXT { x, y }
    };
    let told = positions
        .given()
        .filter(|_| count > 0)
        .and_then(|positions| positions.read_all(count).ok())
        .map(|positions| Positions {
            samples: vk::SampleCountFlags::from_raw(samples),
            grid,
            places: positions.into_iter().map(place).collect(),
        });
    record(slot, move |recording| {
        recording.told.positions.clone_from(&told);
        recording.tell_positions();
        Ok(())
    });
}

pub(super) fn set_depth_bias(slot: ListSlot, bias: u32, clamp: u32, slope: u32) {
    let bias = [bias, clamp, slope].map(f32::from_bits);
    record(slot, move |recording| {
        recording.bias_depth(bias);
        Ok(())
    });
}

pub(super) fn set_pipeline(slot: ListSlot, pipeline: Slot<Pipeline>) {
    let pipeline = pipeline.get();
    record(slot, move |recording| {
        recording.bind(pipeline);
        Ok(())
    });
}

pub(super) fn set_heaps(slot: ListSlot, count: u32, heaps: Handles) {
    let keeps_heaps = count == 0 && slot.get().is_some_and(|list| list.is_bundle);
    if keeps_heaps {
        return;
    }
    let heaps: Vec<_> = Slot::<DescriptorHeap>::read_all(heaps, count as usize)
        .flatten()
        .collect();
    record(slot, move |recording| {
        let find = |kind: Kind| heaps.iter().copied().find(|heap| heap.kind() == kind);
        recording.resources = find(Kind::Resources);
        recording.samplers = find(Kind::Samplers);
        recording.is_heap_dirty = true;
        Ok(())
    });
}

pub(super) fn set_root<const IS_COMPUTE: bool>(slot: ListSlot, root: Slot<RootSignature>) {
    let root = root.get();
    record(slot, move |recording| {
        let arguments = recording.arguments(IS_COMPUTE);
        arguments.root = root;
        arguments.forget();
        Ok(())
    });
}

fn set_argument<const N: usize>(
    slot: ListSlot,
    is_compute: bool,
    parameter: u32,
    beyond: u32,
    words: [u32; N],
) {
    record(slot, move |recording| {
        if let Some(at) = recording.argument(is_compute, parameter) {
            recording.set_words(is_compute, at + beyond as usize, &words);
        }
        Ok(())
    });
}

pub(super) fn set_table<const IS_COMPUTE: bool>(slot: ListSlot, parameter: u32, handle: u64) {
    set_argument(slot, IS_COMPUTE, parameter, 0, [index_of(handle)]);
}

pub(super) fn set_constant<const IS_COMPUTE: bool>(
    slot: ListSlot,
    parameter: u32,
    value: u32,
    beyond: u32,
) {
    set_argument(slot, IS_COMPUTE, parameter, beyond, [value]);
}

pub(super) fn set_constants<const IS_COMPUTE: bool>(
    slot: ListSlot,
    parameter: u32,
    count: u32,
    values: User<u32>,
    beyond: u32,
) {
    let values = read_array::<_, 16>(values, (count as usize).min(ROOT_WORDS));
    record(slot, move |recording| {
        if let Some(at) = recording.argument(IS_COMPUTE, parameter) {
            recording.set_words(IS_COMPUTE, at + beyond as usize, &values);
        }
        Ok(())
    });
}

pub(super) fn set_view<const IS_COMPUTE: bool>(slot: ListSlot, parameter: u32, address: u64) {
    set_argument(slot, IS_COMPUTE, parameter, 0, halves(address));
}

pub(super) fn set_indices(slot: ListSlot, view: User<IndexView>) {
    const R16_UINT: u32 = 57;
    let Some(view) = view.given().and_then(|view| view.read().ok()) else {
        return;
    };
    let Some(rest) = addresses::rest(view.address) else {
        return;
    };
    let kind = if view.format == R16_UINT {
        vk::IndexType::UINT16
    } else {
        vk::IndexType::UINT32
    };
    let indices = Indices {
        address: view.address,
        len: u64::from(view.len).min(rest),
        kind,
    };
    record(slot, move |recording| {
        recording.told.indices = Some(indices);
        recording.tell_indices(&indices);
        Ok(())
    });
}

pub(super) fn set_vertices(slot: ListSlot, first: u32, count: u32, views: User<VertexView>) {
    let room = VERTEX_BUFFERS.saturating_sub(first as usize);
    let count = room.min(count as usize);
    let views = read_array::<_, 4>(views, count);
    if count == 0 {
        return;
    }
    let range = first as usize..first as usize + count;
    record(slot, move |recording| {
        for (nth, index) in range.clone().enumerate() {
            recording.told.vertices.set(index, views.get(nth));
        }
        recording.tell_vertices(range.clone());
        Ok(())
    });
}

pub(super) fn set_streams(slot: ListSlot, first: u32, count: u32, views: User<StreamView>) {
    let views: Vec<Stream> = (0..(count as usize).min(STREAMS))
        .map(|index| {
            let view = views.given().and_then(|views| views.at(index).read().ok());
            let found = view.and_then(|view| {
                let rest = addresses::rest(view.address)?;
                let counter = addresses::rest(view.filled).map(|_| view.filled);
                Some(Stream {
                    address: view.address,
                    len: view.len.min(rest),
                    counter: counter.unwrap_or_default(),
                })
            });
            found.unwrap_or_default()
        })
        .collect();
    record(slot, move |recording| {
        recording.end_capture();
        for (index, view) in (first as usize..STREAMS).zip(&views) {
            recording.streams[index] = *view;
        }
        recording.stream_count = recording
            .streams
            .iter()
            .rposition(|stream| stream.address != 0)
            .map_or(0, |last| last + 1);
        Ok(())
    });
}

pub(super) fn set_targets(
    slot: ListSlot,
    count: u32,
    handles: User<u64>,
    is_range: u32,
    depth: User<u64>,
) {
    let count = (count as usize).min(TARGETS);
    let mut targets = [None; TARGETS];
    let first = handles.given().and_then(|handles| handles.read().ok());
    for (index, target) in targets[..count].iter_mut().enumerate() {
        *target = if is_range != 0 {
            first.and_then(Place::of).and_then(|place| {
                Place {
                    index: place.index + index,
                    ..place
                }
                .target()
            })
        } else {
            handles
                .at(index)
                .read()
                .ok()
                .and_then(Place::of)
                .and_then(Place::target)
        };
    }
    let depth = depth
        .given()
        .and_then(|depth| depth.read().ok())
        .and_then(Place::of)
        .and_then(Place::target);
    record(slot, move |recording| {
        recording.end_drawing();
        recording.targets = targets;
        recording.target_count = count;
        recording.depth = depth;
        Ok(())
    });
}

pub(super) fn order(slot: ListSlot, count: u32, barriers: User<states::Barrier>) {
    let Some(list) = slot.get() else {
        return;
    };
    let mut merged = vk::MemoryBarrier2::default();
    for index in 0..count as usize {
        if let Ok(barrier) = barriers.at(index).read() {
            states::add_barrier(&mut merged, &barrier, &list.device.abilities);
        }
    }
    if merged.src_stage_mask.is_empty() && merged.dst_stage_mask.is_empty() {
        return;
    }
    tracing::trace!(?merged, "barrier");
    record(slot, move |recording| {
        recording.order(merged);
        Ok(())
    });
}

fn resource_at(placement: User<Placement>) -> Option<(&'static Resource, u64)> {
    let placement = placement.read().ok()?;
    Some((
        super::descriptor::resource_of(placement.resource)?,
        placement.offset,
    ))
}

pub(super) fn copy_bytes(slot: ListSlot, to: User<Placement>, from: User<Placement>, len: u64) {
    let (Some((to, to_offset)), Some((from, from_offset))) = (resource_at(to), resource_at(from))
    else {
        return;
    };
    let (Some(to), Some(from)) = (to.bytes(), from.bytes()) else {
        return;
    };
    if len > 0 {
        let (from, to) = (from.address + from_offset, to.address + to_offset);
        copy_memory(slot, from, to, len);
    }
}

fn copy_memory(slot: ListSlot, from: u64, to: u64, len: u64) {
    record(slot, move |recording| {
        recording.stop_drawing();
        let copy = memory_copy(from, to, len);
        recording.device.copy(recording.commands, &[copy]);
        Ok(())
    });
}

pub(super) fn copy_tiles(
    slot: ListSlot,
    resource: Slot<Resource>,
    corner: User<Corner>,
    size: User<RegionSize>,
    buffer: Slot<Resource>,
    offset: u64,
    flags: u32,
) {
    const TO_BUFFER: u32 = 4;
    let (Some(resource), Some(bytes)) = (resource.get(), buffer.get().and_then(Resource::bytes))
    else {
        return;
    };
    let (Ok(corner), Ok(size)) = (corner.read(), size.read()) else {
        return;
    };
    let Some(copies) = Copies::new(resource, &corner, &size, offset) else {
        return;
    };
    let is_to_buffer = flags & TO_BUFFER != 0;
    record(slot, move |recording| {
        recording.stop_drawing();
        let (device, commands) = (recording.device, recording.commands);
        let memory = range(bytes.address, bytes.len);
        match (&copies, &resource.contained) {
            (Copies::Texels(regions), Contained::Texture(texture)) if is_to_buffer => {
                device.copy_from_image(commands, texture.image, memory, regions);
            }
            (Copies::Texels(regions), Contained::Texture(texture)) => {
                device.copy_to_image(commands, memory, texture.image, regions);
            }
            (Copies::Bytes(regions), Contained::Bytes(tiles)) => {
                let turned: Vec<_> = regions
                    .iter()
                    .map(|region| {
                        let tile = tiles.address + region.src_offset;
                        let linear = bytes.address + region.dst_offset;
                        let (from, to) = if is_to_buffer {
                            (tile, linear)
                        } else {
                            (linear, tile)
                        };
                        memory_copy(from, to, region.size)
                    })
                    .collect();
                device.copy(commands, &turned);
            }
            _ => {}
        }
        Ok(())
    });
}

const GENERAL: vk::ImageLayout = vk::ImageLayout::GENERAL;

pub(super) fn copy_resource(slot: ListSlot, to: Slot<Resource>, from: Slot<Resource>) {
    let (Some(to), Some(from)) = (to.get(), from.get()) else {
        return;
    };
    if let (Some(to), Some(from)) = (to.bytes(), from.bytes()) {
        copy_memory(slot, from.address, to.address, from.len.min(to.len));
        return;
    }
    let (Some(to), Some(from)) = (to.texture(), from.texture()) else {
        return;
    };
    record(slot, move |recording| {
        recording.stop_drawing();
        let copies: Vec<_> = (0..from.level_count.min(to.level_count))
            .flat_map(|level| (0..from.plane_count()).map(move |plane| (level, plane)))
            .map(|(level, plane)| {
                let layers = |texture: &Texture| {
                    let aspects = { texture.plane(plane).and_then(|plane| plane.aspect) }
                        .unwrap_or(texture.format.aspects());
                    vk::ImageSubresourceLayers::default()
                        .aspect_mask(aspects)
                        .mip_level(level)
                        .layer_count(texture.layer_count.min(to.layer_count))
                };
                vk::ImageCopy::default()
                    .src_subresource(layers(from))
                    .dst_subresource(layers(to))
                    .extent(from.plane_extent(level, plane))
            })
            .collect();
        unsafe {
            recording.device.raw.cmd_copy_image(
                recording.commands,
                from.image,
                GENERAL,
                to.image,
                GENERAL,
                &copies,
            );
        }
        Ok(())
    });
}

#[derive(Clone, Copy, Debug)]
enum Texels {
    Part(&'static Texture, u32),
    Rows(&'static Bytes, u64, RowLayout),
}

fn texels(placement: User<Placement>, layout: User<PlacedLayout>) -> Option<Texels> {
    const SUBRESOURCE: u32 = 0x40;
    const PHYSICAL_ROWS: u32 = 1;
    let (resource, offset) = resource_at(placement)?;
    let layout = layout.read().ok()?;
    if layout.kind == SUBRESOURCE {
        return Some(Texels::Part(resource.texture()?, offset as u32));
    }
    let rows = if layout.kind == PHYSICAL_ROWS {
        let [format, width, height, depth, row_len, slice_len] =
            User::<[u32; 6]>::new(layout.layout).read().ok()?;
        RowLayout {
            format,
            width,
            height,
            depth,
            physical: [width, height, depth],
            row_len,
            slice_len,
        }
    } else {
        User::<RowLayout>::new(layout.layout).read().ok()?
    };
    Some(Texels::Rows(resource.bytes()?, offset, rows))
}

pub(super) fn layers_of(texture: &Texture, subresource: u32) -> vk::ImageSubresourceLayers {
    let (aspects, level, layer) = texture.part(subresource);
    vk::ImageSubresourceLayers::default()
        .aspect_mask(aspects)
        .mip_level(level)
        .base_array_layer(layer)
        .layer_count(1)
}

impl Texture {
    fn turns_depth(&self, subresource: u32) -> bool {
        let (aspects, ..) = self.part(subresource);
        self.format.is_real_for_24_bits() && aspects.contains(vk::ImageAspectFlags::DEPTH)
    }
}

fn row_copy(
    texture: &Texture,
    offset: u64,
    rows: &RowLayout,
    corner: vk::Offset3D,
) -> vk::BufferImageCopy {
    let format = Format::color(rows.format)
        .filter(|_| {
            !texture
                .format
                .aspects()
                .contains(vk::ImageAspectFlags::DEPTH)
        })
        .unwrap_or(Format {
            raw: vk::Format::UNDEFINED,
            len: Format::depth_len(rows.format),
            block: 1,
            layout: Layout::Whole,
        });
    let block = format.block.max(1);
    let start = u64::from(rows.slice_len) * corner.z as u64
        + u64::from(rows.row_len) * (corner.y as u64 / u64::from(block))
        + u64::from(format.len) * (corner.x as u64 / u64::from(block));
    vk::BufferImageCopy::default()
        .buffer_offset(offset + start)
        .buffer_row_length(rows.row_len / format.len.max(1) * block)
        .buffer_image_height(rows.height.next_multiple_of(block))
}

#[allow(clippy::too_many_arguments)]
pub(super) fn copy_texels(
    slot: ListSlot,
    to: User<Placement>,
    to_layout: User<PlacedLayout>,
    x: u32,
    y: u32,
    z: u32,
    from: User<Placement>,
    from_layout: User<PlacedLayout>,
    area: User<Area>,
) {
    let (Some(to), Some(from)) = (texels(to, to_layout), texels(from, from_layout)) else {
        return;
    };
    let whole = match &from {
        Texels::Part(texture, part) => {
            let extent = texture.part_extent(*part);
            vk::Extent3D {
                width: extent.width * texture.texels_across(),
                ..extent
            }
        }
        Texels::Rows(_, _, rows) => vk::Extent3D {
            width: rows.width,
            height: rows.height,
            depth: rows.depth.max(1),
        },
    };
    let area = area
        .given()
        .and_then(|area| area.read().ok())
        .unwrap_or(Area {
            left: 0,
            top: 0,
            front: 0,
            right: whole.width as i32,
            bottom: whole.height as i32,
            back: whole.depth as i32,
        });
    let across = match (&from, &to) {
        (Texels::Part(texture, _), _) | (_, Texels::Part(texture, _)) => texture.texels_across(),
        _ => 1,
    };
    let corner = vk::Offset3D {
        x: area.left / across as i32,
        y: area.top,
        z: area.front,
    };
    let extent = vk::Extent3D {
        width: ((area.right - area.left).max(0) as u32).div_ceil(across),
        height: (area.bottom - area.top).max(0) as u32,
        depth: (area.back - area.front).max(0) as u32,
    };
    if extent.width == 0 || extent.height == 0 || extent.depth == 0 {
        return;
    }
    let place = vk::Offset3D {
        x: (x / across) as i32,
        y: y as i32,
        z: z as i32,
    };
    record(slot, move |recording| {
        recording.stop_drawing();
        let (raw, commands) = (&recording.device.raw, recording.commands);
        match (from, to) {
            (Texels::Part(from, part), Texels::Part(to, to_part)) => {
                let copies = [vk::ImageCopy::default()
                    .src_subresource(layers_of(from, part))
                    .src_offset(corner)
                    .dst_subresource(layers_of(to, to_part))
                    .dst_offset(place)
                    .extent(extent)];
                unsafe {
                    raw.cmd_copy_image(commands, from.image, GENERAL, to.image, GENERAL, &copies);
                }
            }
            (Texels::Rows(bytes, offset, rows), Texels::Part(to, part)) => {
                let memory = range(bytes.address, bytes.len);
                let copies = [row_copy(to, offset, &rows, corner)
                    .image_subresource(layers_of(to, part))
                    .image_offset(place)
                    .image_extent(extent)];
                let turns_depth = to.turns_depth(part);
                if turns_depth && recording.can_draw() {
                    let len = scratch_len(&copies);
                    let scratch = recording.pool.own_scratch(recording.device, len)?;
                    recording
                        .device
                        .copy_depth_in(commands, memory, to.image, &copies, &scratch);
                    recording.restore_compute();
                } else {
                    if turns_depth {
                        tracing::warn!("depth of 24 bits copied as real numbers by this queue");
                    }
                    recording
                        .device
                        .copy_to_image(commands, memory, to.image, &copies);
                }
            }
            (Texels::Part(from, part), Texels::Rows(bytes, offset, rows)) => {
                let memory = range(bytes.address, bytes.len);
                let copies = [row_copy(from, offset, &rows, place)
                    .image_subresource(layers_of(from, part))
                    .image_offset(corner)
                    .image_extent(extent)];
                if from.turns_depth(part) {
                    let device = recording.device;
                    device.copy_depth_out(commands, from.image, memory, &copies);
                    recording.restore_compute();
                } else {
                    recording
                        .device
                        .copy_from_image(commands, from.image, memory, &copies);
                }
            }
            (Texels::Rows(..), Texels::Rows(..)) => {
                tracing::warn!("copy of rows between buffers");
            }
        }
        Ok(())
    });
}

pub(super) fn begin_query(slot: ListSlot, heap: Slot<QueryHeap>, kind: u32, index: u32) {
    if let Some(heap) = heap.get() {
        record(slot, move |recording| {
            recording.stop_drawing();
            heap.begin(recording, kind, index);
            recording.note_query(true);
            Ok(())
        });
    }
}

pub(super) fn end_query(slot: ListSlot, heap: Slot<QueryHeap>, kind: u32, index: u32) {
    if let Some(heap) = heap.get() {
        record(slot, move |recording| {
            recording.stop_drawing();
            heap.end(recording, kind, index);
            recording.note_query(false);
            Ok(())
        });
    }
}

pub(super) fn resolve_queries(
    slot: ListSlot,
    heap: Slot<QueryHeap>,
    kind: u32,
    first: u32,
    count: u32,
    to: Slot<Resource>,
    offset: u64,
) {
    let (Some(heap), Some(to)) = (heap.get(), to.get().and_then(Resource::bytes)) else {
        return;
    };
    record(slot, move |recording| {
        recording.stop_drawing();
        heap.resolve(recording, kind, first..first + count, to, offset)
    });
}

pub(super) fn set_predicate(slot: ListSlot, resource: Slot<Resource>, offset: u64, operation: u32) {
    const SKIPS_WHEN_SET: u32 = 1;
    let bytes = resource.get().and_then(Resource::bytes);
    let flags = if operation == SKIPS_WHEN_SET {
        vk::ConditionalRenderingFlagsEXT::INVERTED
    } else {
        vk::ConditionalRenderingFlagsEXT::empty()
    };
    let predicate = bytes.map(|bytes| (bytes.address + offset, flags));
    record(slot, move |recording| {
        recording.predicate = predicate;
        Ok(())
    });
}

pub(super) fn write_immediates(slot: ListSlot, count: u32, values: User<Immediate>, _modes: u64) {
    let values: Vec<_> = (0..count as usize)
        .filter_map(|index| {
            let value = values.at(index).read().ok()?;
            addresses::rest(value.to)?;
            Some((value.to, value.value))
        })
        .collect();
    record(slot, move |recording| {
        recording.stop_drawing();
        for (to, value) in &values {
            recording
                .device
                .update(recording.commands, *to, &value.to_le_bytes());
        }
        Ok(())
    });
}

pub(super) fn nothing(_slot: ListSlot) {}

unsafe impl Send for Recording {}
unsafe impl Sync for Recording {}
