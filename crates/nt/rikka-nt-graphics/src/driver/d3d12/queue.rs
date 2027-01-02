use std::collections::VecDeque;
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::mpsc::{Receiver, Sender};
use std::thread::JoinHandle;

use rikka_nt_kernel::subsystem::User;
use rikka_sync::{Condvar, Mutex};
use rikka_vulkan::vk;
use rikka_vulkan_memory::Placement;

use super::decoder::Order;
use super::device::{DeviceState, Owner};
use super::fence::{self, Fence};
use super::fresh;
use super::heap::{Contained, Heap, Resource};
use super::list::List;
use super::tiles::{Binds, Change, CopiedMapping, Corner, Mapping, RegionSize};
use crate::composition::Shown;
use crate::driver::fields::Handles;
use crate::driver::result;
use crate::driver::slot::Slot;
use crate::fences;
use crate::gpu::{
    Buffer, Device, EVERYTHING, Error, Format, Queue, Timeline, Work, is_lost, noting_loss,
};
use crate::kmt::structures;
use crate::latency;
use crate::schedule::{self, Engine};
use crate::swapchain;

structures! {
    CreateQueue {
        flags: u32,
        mask: u32,
        creation_flags: u32,
        padding: u32,
        group: u64,
    }
    FenceOperation {
        fence: u64,
        value: u64,
        mask: u32,
        end: u32,
    }
}

#[derive(Debug)]
enum Task {
    Run {
        commands: Vec<vk::CommandBuffer>,
        after: u64,
    },
    Decode {
        order: Arc<Order>,
        after: u64,
    },
    Map(&'static Resource, Vec<Change>),
    CopyMapping(&'static Resource, CopiedMapping),
    Wait(Arc<Fence>, u64),
    Signal(Arc<Fence>, u64),
    Present {
        resource: &'static Resource,
        shown: Box<Shown>,
    },
}

unsafe impl Send for Task {}

#[derive(Debug, Default)]
struct Tasks {
    waiting: VecDeque<Task>,
    given: u64,
    done: u64,
    is_closed: bool,
}

#[derive(Debug)]
struct Line {
    tasks: Mutex<Tasks>,
    arrived: Condvar,
    finished: Condvar,
    progress: Arc<Progress>,
}

#[derive(Debug)]
struct Progress {
    device: &'static Device,
    timeline: Arc<Timeline>,
    handed_over: AtomicU64,
}

impl Progress {
    fn finished(&self) -> u64 {
        self.timeline.finished()
    }

    fn is_idle(&self) -> bool {
        self.finished() >= self.handed_over.load(Ordering::Acquire)
    }
}

#[derive(Debug)]
pub(super) struct CommandQueue {
    line: Arc<Line>,
    thread: Option<JoinHandle<()>>,
    runtime: u64,
    pub(super) context: u64,
    name: u32,
}

#[derive(Debug, Default)]
struct Submission {
    waits: Vec<vk::SemaphoreSubmitInfo<'static>>,
    commands: Vec<vk::CommandBufferSubmitInfo<'static>>,
    signals: Vec<vk::SemaphoreSubmitInfo<'static>>,
}

struct Due {
    fence: Arc<Fence>,
    value: u64,
    count: u64,
}

struct Commands {
    device: &'static Device,
    queue: &'static Queue,
    progress: Arc<Progress>,
    count: u64,
    waited: u64,
    submissions: Vec<Submission>,
    due: Vec<Due>,
    pool: vk::CommandPool,
    order: vk::CommandBuffer,
    is_ordered: bool,
    used: VecDeque<(u64, vk::CommandBuffer)>,
    reached: Sender<(u64, Arc<Fence>)>,
    watcher: Option<JoinHandle<()>>,
}

fn all_commands(semaphore: vk::Semaphore, value: u64) -> vk::SemaphoreSubmitInfo<'static> {
    vk::SemaphoreSubmitInfo::default()
        .semaphore(semaphore)
        .value(value)
        .stage_mask(vk::PipelineStageFlags2::ALL_COMMANDS)
}

fn watch(device: &'static Device, timeline: vk::Semaphore, reached: &Receiver<(u64, Arc<Fence>)>) {
    for (count, fence) in reached {
        device.wait_for(timeline, count);
        fence.settle();
    }
}

fn record_order(device: &Device, pool: vk::CommandPool) -> Result<vk::CommandBuffer, Error> {
    let raw = &device.raw;
    let information = vk::CommandBufferAllocateInfo::default()
        .command_pool(pool)
        .command_buffer_count(1);
    let commands = unsafe { raw.allocate_command_buffers(&information)? }[0];
    let information =
        vk::CommandBufferBeginInfo::default().flags(vk::CommandBufferUsageFlags::SIMULTANEOUS_USE);
    unsafe {
        raw.begin_command_buffer(commands, &information)?;
        device.put_barrier(commands, EVERYTHING);
        raw.end_command_buffer(commands)?;
    }
    Ok(commands)
}

impl Commands {
    fn new(device: &'static Device, queue: &'static Queue) -> Result<Self, Error> {
        let information = vk::CommandPoolCreateInfo::default()
            .flags(
                vk::CommandPoolCreateFlags::RESET_COMMAND_BUFFER
                    | vk::CommandPoolCreateFlags::TRANSIENT,
            )
            .queue_family_index(queue.family);
        let pool = unsafe { device.raw.create_command_pool(&information)? };
        let order = record_order(device, pool)?;
        const WATCHER: &str = "rikka-nt-fences";
        let timeline = Arc::new(Timeline::new(device)?);
        let watched = timeline.raw;
        let (reached, fences) = std::sync::mpsc::channel();
        let watcher = rikka_nt_shared::spawn(
            std::thread::Builder::new().name(WATCHER.to_owned()),
            move || watch(device, watched, &fences),
        )?;
        Ok(Self {
            device,
            queue,
            progress: Arc::new(Progress {
                device,
                timeline,
                handed_over: AtomicU64::new(0),
            }),
            count: 0,
            waited: 0,
            submissions: Vec::new(),
            due: Vec::new(),
            pool,
            order,
            is_ordered: false,
            used: VecDeque::new(),
            reached,
            watcher: Some(watcher),
        })
    }

    fn record(
        &mut self,
        record: impl FnOnce(&rikka_vulkan::Device, vk::CommandBuffer),
    ) -> Result<vk::CommandBuffer, Error> {
        let raw = &self.device.raw;
        let is_free = self
            .used
            .front()
            .is_some_and(|(count, _)| *count <= self.progress.finished());
        let commands = if is_free && let Some((_, commands)) = self.used.pop_front() {
            commands
        } else {
            let information = vk::CommandBufferAllocateInfo::default()
                .command_pool(self.pool)
                .command_buffer_count(1);
            let allocated = unsafe { raw.allocate_command_buffers(&information)? };
            allocated[0]
        };
        let information = vk::CommandBufferBeginInfo::default()
            .flags(vk::CommandBufferUsageFlags::ONE_TIME_SUBMIT);
        unsafe {
            raw.begin_command_buffer(commands, &information)?;
            record(raw, commands);
            raw.end_command_buffer(commands)?;
        }
        self.used.push_back((self.count + 1, commands));
        Ok(commands)
    }

    fn open(&mut self) -> &mut Submission {
        if self
            .submissions
            .last()
            .is_none_or(|last| !last.signals.is_empty())
        {
            self.submissions.push(Submission::default());
        }
        let last = self.submissions.len() - 1;
        &mut self.submissions[last]
    }

    fn add(&mut self, commands: impl IntoIterator<Item = vk::CommandBuffer>) {
        let added = commands
            .into_iter()
            .map(|commands| vk::CommandBufferSubmitInfo::default().command_buffer(commands));
        self.open().commands.extend(added);
        self.is_ordered = false;
    }

    fn wait_for(&mut self, semaphore: vk::Semaphore, value: u64) {
        let submission = self.open();
        if !submission.commands.is_empty() {
            self.submissions.push(Submission::default());
        }
        self.open().waits.push(all_commands(semaphore, value));
    }

    fn wait_for_fresh(&mut self, submission: u64) {
        if let Some(timeline) = fresh::timeline()
            && !timeline.is_finished(submission)
        {
            self.wait_for(timeline.raw, submission);
        }
    }

    fn end(&mut self, signals: impl IntoIterator<Item = vk::SemaphoreSubmitInfo<'static>>) {
        self.count += 1;
        let own = all_commands(self.progress.timeline.raw, self.count);
        let submission = self.open();
        submission.signals.extend(signals);
        submission.signals.push(own);
    }

    fn hand_over(&mut self) -> Result<(), Error> {
        if self.submissions.is_empty() {
            return Ok(());
        }
        if is_lost() {
            self.submissions.clear();
            self.due.clear();
            return Ok(());
        }
        if self
            .submissions
            .last()
            .is_some_and(|last| last.signals.is_empty())
        {
            self.end([]);
        }
        let submissions = std::mem::take(&mut self.submissions);
        let submissions: Vec<_> = submissions
            .iter()
            .map(|submission| {
                vk::SubmitInfo2::default()
                    .wait_semaphore_infos(&submission.waits)
                    .command_buffer_infos(&submission.commands)
                    .signal_semaphore_infos(&submission.signals)
            })
            .collect();
        self.progress
            .handed_over
            .store(self.count, Ordering::Release);
        {
            let queue = self.queue.raw.lock();
            let fence = vk::Fence::null();
            noting_loss(unsafe {
                let raw = &self.device.raw;
                raw.queue_submit2(*queue, &submissions, fence)
            })?;
        }
        for due in self.due.drain(..) {
            due.fence.handed_over(due.value);
            let _ = self.reached.send((due.count, due.fence));
        }
        Ok(())
    }

    fn destroy(mut self) {
        let timeline = self.progress.timeline.raw;
        self.device.wait_for(timeline, self.count);
        drop(self.reached);
        if let Some(watcher) = self.watcher.take()
            && watcher.join().is_err()
        {
            tracing::error!("fence thread panicked");
        }
        unsafe {
            self.device.raw.destroy_command_pool(self.pool);
        }
    }

    fn run(&mut self, task: Task) -> Result<(), Error> {
        match task {
            Task::Run { commands, after } => {
                self.wait_for_fresh(after);
                latency::submit();
                self.add(commands);
                self.add([self.order]);
                self.is_ordered = true;
                Ok(())
            }
            Task::Map(resource, changes) => self.bind(resource, &changes),
            Task::CopyMapping(resource, mapping) => self.bind(resource, &mapping.changes()),
            Task::Wait(fence, value) => {
                if !fence.is_handed_over(value) {
                    self.hand_over()?;
                    fence.wait_until_handed_over(value);
                }
                self.wait_for(fence.semaphore(), value);
                self.waited = self.count + 1;
                Ok(())
            }
            Task::Decode { order, after } => {
                self.wait_for_fresh(after);
                self.decode(&order)
            }
            Task::Signal(fence, value) => self.signal(&fence, value),
            Task::Present { resource, shown } => {
                let presented = self.present(resource, &shown);
                if let Some((fence, value)) = shown.freed() {
                    self.signal(&fence, value)?;
                }
                shown.finish();
                presented
            }
        }
    }

    fn finish(&mut self) -> Result<(), Error> {
        self.hand_over()?;
        self.device.wait_for(self.progress.timeline.raw, self.count);
        Ok(())
    }

    fn decode(&mut self, order: &Order) -> Result<(), Error> {
        let decoded = if let Some(coded) = order.coded() {
            if self.progress.finished() < self.waited {
                self.finish()?;
            }
            order.decode(coded)
        } else {
            let usage = vk::BufferUsageFlags2::TRANSFER_DST;
            let len = order.coded_len();
            let buffer = Buffer::new(self.device, len, usage, Placement::Readback)?;
            let device = self.device;
            let commands =
                self.record(|_, commands| order.read_back(device, commands, buffer.address))?;
            self.add([commands]);
            self.finish()?;
            let coded = buffer.mapped.map(|mapped| unsafe {
                std::slice::from_raw_parts(mapped as *const u8, len as usize)
            });
            let decoded = coded.and_then(|coded| order.decode(coded));
            buffer.destroy(self.device);
            decoded
        };
        let Some(decoded) = decoded else {
            return Ok(());
        };
        let commands = self.record(|raw, commands| order.hand_on(raw, commands, &decoded))?;
        let (semaphore, value) = decoded.ready;
        self.wait_for(semaphore, value);
        self.add([commands, self.order]);
        self.is_ordered = true;
        decoded
            .release
            .after(&self.progress.timeline, self.count + 1);
        Ok(())
    }

    fn bind(&mut self, resource: &Resource, changes: &[Change]) -> Result<(), Error> {
        let Some(binds) = Binds::new(resource, changes) else {
            return Ok(());
        };
        self.hand_over()?;
        let texels = [vk::SparseImageMemoryBindInfo::default()
            .image(binds.image)
            .binds(&binds.texels)];
        let packed = [vk::SparseImageOpaqueMemoryBindInfo::default()
            .image(binds.image)
            .binds(&binds.bytes)];
        let bytes = [vk::SparseBufferMemoryBindInfo::default()
            .buffer(binds.buffer)
            .binds(&binds.bytes)];
        let is_buffer = binds.buffer != vk::Buffer::null();
        let (before, after) = ([self.count], [self.count + 1]);
        let semaphores = [self.progress.timeline.raw];
        let mut counts = vk::TimelineSemaphoreSubmitInfo::default()
            .wait_semaphore_values(&before)
            .signal_semaphore_values(&after);
        let mut information = vk::BindSparseInfo::default()
            .wait_semaphores(&semaphores)
            .signal_semaphores(&semaphores)
            .push_next(&mut counts);
        if is_buffer {
            information = information.buffer_binds(&bytes);
        } else {
            if !binds.texels.is_empty() {
                information = information.image_binds(&texels);
            }
            if !binds.bytes.is_empty() {
                information = information.image_opaque_binds(&packed);
            }
        }
        let queue = self.queue.raw.lock();
        noting_loss(unsafe {
            self.device
                .raw
                .queue_bind_sparse(*queue, &[information], vk::Fence::null())
        })?;
        drop(queue);
        self.count += 1;
        self.progress
            .handed_over
            .store(self.count, Ordering::Release);
        self.wait_for(self.progress.timeline.raw, self.count);
        Ok(())
    }

    fn signal(&mut self, fence: &Arc<Fence>, value: u64) -> Result<(), Error> {
        let is_due = |due: &Due| Arc::ptr_eq(&due.fence, fence) && due.value >= value;
        if self.due.iter().any(is_due) {
            self.hand_over()?;
        }
        let grows = fence.prepare(value)?;
        let is_ordered = self.is_ordered;
        let device = self.device;
        let commands = self.record(|_, commands| {
            if !is_ordered {
                device.put_barrier(commands, EVERYTHING);
            }
            fence.record(device, commands, value);
        })?;
        self.add([commands]);
        self.end(grows.then(|| all_commands(fence.semaphore(), value)));
        self.due.push(Due {
            fence: fence.clone(),
            value,
            count: self.count,
        });
        Ok(())
    }

    fn present(&mut self, resource: &'static Resource, shown: &Shown) -> Result<(), Error> {
        let Contained::Texture(texture) = &resource.contained else {
            return Ok(());
        };
        let extent = vk::Extent2D {
            width: texture.extent.width,
            height: texture.extent.height,
        };
        self.hand_over()?;
        let coloring = shown.coloring(texture.format.raw);
        let has_alpha = shown.has_alpha && Format::has_alpha(texture.number);
        let pending = swapchain::begin_with(self.device, shown.to, extent, coloring, has_alpha)?;
        let Some(pending) = pending else {
            return Ok(());
        };
        let family = self.queue.family;
        let commands = self.record(|raw, commands| {
            swapchain::copy_into(
                raw,
                commands,
                (texture.image, 0),
                swapchain::Place::whole(extent),
                &shown.changes,
                &pending,
                family,
            );
        })?;
        self.add([commands]);
        self.end([all_commands(pending.finished, 0)]);
        self.hand_over()?;
        if let Some(frame) = shown.frame {
            frame.hand_over(self.progress.timeline.clone(), self.count);
        }
        swapchain::show(self.device, shown, &pending)
    }
}

impl Line {
    fn new(progress: Arc<Progress>) -> Self {
        Self {
            tasks: Mutex::default(),
            arrived: Condvar::default(),
            finished: Condvar::default(),
            progress,
        }
    }

    fn push(&self, task: Task) {
        self.push_to(&mut self.tasks.lock(), task);
    }

    fn push_to(&self, tasks: &mut Tasks, task: Task) {
        tasks.waiting.push_back(task);
        tasks.given += 1;
        self.arrived.notify_one();
    }

    fn serve(&self, commands: &mut Commands) {
        let log = |done: Result<(), Error>| {
            if let Err(error) = done {
                tracing::error!("queue failed: {error}");
            }
        };
        loop {
            let is_idle = |tasks: &mut Tasks| tasks.waiting.is_empty() && !tasks.is_closed;
            let next = {
                let mut tasks = self.arrived.wait_while(self.tasks.lock(), is_idle);
                std::mem::take(&mut tasks.waiting)
            };
            if next.is_empty() {
                return;
            }
            let count = next.len() as u64;
            for task in next {
                log(commands.run(task));
            }
            log(commands.hand_over());
            self.tasks.lock().done += count;
            self.finished.notify_all();
        }
    }

    fn wait_for(&self, count: u64) {
        let tasks = self.tasks.lock();
        drop(
            self.finished
                .wait_while(tasks, |tasks| tasks.given - tasks.done > count),
        );
    }
}

impl Engine for Line {
    fn signal(&self, fence: Arc<Fence>, value: u64) {
        let mut tasks = self.tasks.lock();
        let is_done = tasks.given == tasks.done && self.progress.is_idle();
        if !is_done {
            self.push_to(&mut tasks, Task::Signal(fence, value));
        } else if let Err(status) = fences::signal(&fence, value) {
            tracing::error!("failed to signal fence: {status}");
        }
    }

    fn wait(&self, fence: Arc<Fence>, value: u64) {
        self.push(Task::Wait(fence, value));
    }
}

impl CommandQueue {
    fn new(state: &DeviceState, work: Work, runtime: u64) -> Result<Self, Error> {
        const NAME: &str = "rikka-nt-d3d12";
        let device = state.gpu;
        let mut commands = Commands::new(device, device.queue(work))?;
        let line = Arc::new(Line::new(commands.progress.clone()));
        let served = line.clone();
        let thread = rikka_nt_shared::spawn(
            std::thread::Builder::new().name(NAME.to_owned()),
            move || {
                served.serve(&mut commands);
                commands.destroy();
            },
        )?;
        let (context, name) = state.open_context(runtime)?;
        schedule::attach(name, line.clone());
        Ok(Self {
            line,
            thread: Some(thread),
            runtime,
            context,
            name,
        })
    }
}

impl Drop for CommandQueue {
    fn drop(&mut self) {
        schedule::detach(self.name);
        self.line.tasks.lock().is_closed = true;
        self.line.arrived.notify_one();
        if let Some(thread) = self.thread.take()
            && thread.join().is_err()
        {
            tracing::error!("queue thread panicked");
        }
    }
}

pub(super) mod flag {
    pub(in super::super) const GRAPHICS: u32 = 0x1;
    pub(in super::super) const DECODES: u32 = 0x10;
    pub(in super::super) const PROCESSES: u32 = 0x20;
}

pub(super) fn work_of(flags: u32) -> Work {
    if flags & (flag::GRAPHICS | flag::PROCESSES) != 0 {
        Work::Graphics
    } else {
        Work::Compute
    }
}

pub(super) fn create(
    owner: Owner,
    request: User<CreateQueue>,
    slot: Slot<CommandQueue>,
    runtime: u64,
) -> u32 {
    let made = || -> Result<(), Error> {
        let state = owner.get().ok_or(Error::NoGpu)?;
        let asked = request.read()?;
        tracing::debug!(?asked, "queue");
        let queue = CommandQueue::new(state, work_of(asked.flags), runtime)?;
        slot.put(Some(Box::new(queue)))?;
        state.add_queue(slot.get());
        Ok(())
    };
    result::made(made())
}

pub(super) fn destroy(owner: Owner, slot: Slot<CommandQueue>) {
    if let (Some(state), Some(queue)) = (owner.get(), slot.get()) {
        state.remove_queue(queue);
        state.close_context(queue.runtime, queue.context);
    }
    slot.take();
}

pub(super) fn execute(slot: Slot<CommandQueue>, count: u32, lists: Handles) {
    let Some(queue) = slot.get() else {
        return;
    };
    let after = match fresh::settle(queue.line.progress.device) {
        Ok(after) => after,
        Err(error) => return tracing::error!("failed to make resources ready: {error}"),
    };
    let mut commands = Vec::new();
    let run = |commands: &mut Vec<vk::CommandBuffer>| {
        if !commands.is_empty() {
            let commands = std::mem::take(commands);
            queue.line.push(Task::Run { commands, after });
        }
    };
    for list in Slot::<List>::read_all(lists, count as usize).flatten() {
        for order in list.orders() {
            run(&mut commands);
            queue.line.push(Task::Decode { order, after });
        }
        commands.extend(list.commands());
    }
    run(&mut commands);
}

#[allow(clippy::too_many_arguments)]
pub(super) fn map_tiles(
    slot: Slot<CommandQueue>,
    resource: Slot<Resource>,
    region_count: u32,
    corners: User<Corner>,
    sizes: User<RegionSize>,
    heap: Slot<Heap>,
    range_count: u32,
    flags: User<u32>,
    starts: User<u32>,
    counts: User<u32>,
    _hazards: u32,
) {
    let (Some(queue), Some(resource)) = (slot.get(), resource.get()) else {
        return;
    };
    let mapping = Mapping {
        region_count,
        corners,
        sizes,
        range_count,
        flags,
        starts,
        counts,
    };
    match mapping.changes(resource, heap.get()) {
        Ok(changes) => queue.line.push(Task::Map(resource, changes)),
        Err(status) => tracing::error!("failed to read tile mappings: {status}"),
    }
}

pub(super) fn copy_mappings(
    slot: Slot<CommandQueue>,
    to: Slot<Resource>,
    to_corner: User<Corner>,
    from: Slot<Resource>,
    from_corner: User<Corner>,
    size: User<RegionSize>,
    _hazards: u32,
) {
    let (Some(queue), Some(to), Some(from)) = (slot.get(), to.get(), from.get()) else {
        return;
    };
    let (Ok(to_corner), Ok(from_corner), Ok(size)) =
        (to_corner.read(), from_corner.read(), size.read())
    else {
        return;
    };
    if let Some(mapping) = CopiedMapping::new(to, &to_corner, from, &from_corner, &size) {
        queue.line.push(Task::CopyMapping(to, mapping));
    }
}

pub(super) fn signal(slot: Slot<CommandQueue>, request: User<FenceOperation>) {
    let (Some(queue), Ok(asked)) = (slot.get(), request.read()) else {
        return;
    };
    if let Some(fence) = fence::behind(asked.fence) {
        queue.line.signal(fence, asked.value);
    }
}

pub(super) fn wait(slot: Slot<CommandQueue>, request: User<FenceOperation>) {
    let (Some(queue), Ok(asked)) = (slot.get(), request.read()) else {
        return;
    };
    if let Some(fence) = fence::behind(asked.fence) {
        queue.line.wait(fence, asked.value);
    }
}

impl CommandQueue {
    pub(super) fn present(&self, resource: &'static Resource, shown: Shown) {
        const MOST_AHEAD: u64 = 6;
        let shown = Box::new(shown);
        self.line.push(Task::Present { resource, shown });
        self.line.wait_for(MOST_AHEAD);
    }
}
