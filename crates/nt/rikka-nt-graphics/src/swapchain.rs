use std::collections::HashMap;
use std::os::fd::{AsFd as _, FromRawFd as _, OwnedFd};
use std::path::PathBuf;
use std::sync::atomic::{AtomicI64, AtomicU64, Ordering};
use std::sync::{Arc, OnceLock};
use std::time::{Duration, Instant};

use rikka_nt_kernel::subsystem::{ObjectRef, performance_counter, preferences};
use rikka_nt_shared::{Condvar, Descriptor, Mutex};
use rikka_sync::{RwLock, RwLockReadGuard};
use rikka_syncobj::{Handle, RenderNode};
use rikka_vulkan::vk;

use crate::color::{ColorSpace, Coloring, Light};
use crate::composition::Shown;
use crate::exported::{ExportedImage, Maker, Wanted, modifiers_of, render_node_of};
use crate::gpu::{Device, Error, Gpu, volume_of};

/// What the display shows.
#[derive(Clone, Copy, Debug)]
pub struct Mode {
    pub width: u32,
    pub height: u32,
    /// In thousandths of a hertz.
    pub refresh: u32,
}

/// Where pictures are shown, which the window manager knows.
pub trait Screen: Send + Sync + 'static {
    /// How the display can read pictures of a DRM format from memory; nothing
    /// without a display.
    fn modifiers(&self, format: u32) -> Vec<u64>;

    fn mode(&self) -> Mode;

    /// Whether the display knows how to show pictures with such colours.
    fn takes(&self, space: ColorSpace) -> bool;

    fn light(&self) -> Light;

    /// How large the client area of a window is.
    fn size(&self, window: u64) -> Option<[u32; 2]>;

    /// Notes that a program puts a picture into an area of the client area of a
    /// window, by the left, upper, right and lower edge, and tells what shows
    /// pictures now. Asked in the order in which the program presents and
    /// paints, for what it paints over a picture shows instead of it.
    fn cover(&self, window: u64, area: [i32; 4]) -> Option<Covered>;

    /// How round the corners of the client area are.
    fn corner_radius(&self, window: u64) -> f32;

    /// Whether what is behind a window shows wherever its pictures are
    /// translucent.
    fn shows_through(&self, window: u64) -> bool;

    /// The window a device context draws to, if it is of one.
    fn window_of(&self, dc: u64) -> Option<u64>;

    /// Shows a picture in the client area of a window.
    fn show(&self, window: u64, frame: Frame) -> bool;

    /// Has a window show the pictures of surfaces, the lowest first, and no
    /// longer those it did.
    fn arrange(&self, window: u64, layers: Vec<Layer>) -> bool;

    /// Has what is below a window show blurred in an area of its client area, by
    /// the left, upper, right and lower edge, and nowhere else.
    fn show_below(&self, window: u64, area: Option<[i32; 4]>);

    /// Has visuals of a window show other windows, and no longer those they
    /// did.
    fn show_windows(&self, window: u64, shown: Vec<ShownWindow>);

    /// Has the process whose visuals a window shows arrange them anew.
    fn place_visuals(&self, window: u64);

    /// Shows the next picture of a surface that is among those of a window.
    fn show_layer(&self, window: u64, surface: u32, frame: Frame) -> bool;
}

/// What of the client area of a window shows pictures rather than what its
/// program painted.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Covered {
    /// How large the client area is.
    pub size: [u32; 2],
    /// The left, upper, right and lower edge of that part, if it is not all.
    pub part: Option<[i32; 4]>,
}

/// Where the pictures of a surface show in the client area of a window.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Layer {
    pub surface: u32,
    /// Its left, upper, right and lower edge.
    pub area: [i32; 4],
    /// The part of the picture that shows there, by the same edges.
    pub source: [f32; 4],
    /// From 0 to 1.
    pub opacity: f32,
    /// Whether it also shows above the child windows of the window.
    pub is_above_children: bool,
}

/// Where a window shows in the client area of another one.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ShownWindow {
    pub window: u64,
    /// Where its left upper corner goes.
    pub corner: [i32; 2],
    /// The left, upper, right and lower edge of where it shows at most.
    pub clip: [i32; 4],
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(crate) enum Destination {
    Window(u64),
    Surface { number: u32, is_translucent: bool },
}

impl Destination {
    fn is_translucent(self, screen: &dyn Screen, has_alpha: bool) -> bool {
        match self {
            Self::Window(window) => has_alpha && screen.shows_through(window),
            Self::Surface { is_translucent, .. } => is_translucent,
        }
    }

    fn show(self, frame: Frame) -> bool {
        let screen = SCREEN.get();
        match self {
            Self::Window(window) => screen.is_some_and(|screen| screen.show(window, frame)),
            Self::Surface { number, .. } => crate::composition::show_picture(number, frame),
        }
    }
}

/// Who shows pictures, if anyone does.
pub fn screen() -> Option<&'static dyn Screen> {
    SCREEN.get().map(|screen| &**screen)
}

static SCREEN: OnceLock<Box<dyn Screen>> = OnceLock::new();

/// Tells the graphics kernel who shows its pictures.
pub fn set_screen(screen: impl Screen) {
    if SCREEN.set(Box::new(screen)).is_err() {
        tracing::warn!("there is a screen already");
    }
}

/// Memory with a picture, as the display needs to know it.
#[derive(Debug)]
pub struct Picture {
    /// Tells pictures of the process apart.
    pub key: u64,
    pub memory: Descriptor,
    /// The timeline both sides signal on, as a file.
    pub timeline: Descriptor,
    pub width: u32,
    pub height: u32,
    pub format: u32,
    pub modifier: u64,
    /// Offset and stride of each plane.
    pub planes: Vec<(u32, u32)>,
}

/// How often the display took a new picture of a window.
#[derive(Debug, Default)]
pub struct Pace {
    shown: Mutex<u64>,
    shown_at: AtomicI64,
    changed: Condvar,
    told: Mutex<Option<ObjectRef>>,
    seen: Mutex<Seen>,
    appeared: Condvar,
    next: Mutex<Option<Instant>>,
}

#[derive(Debug)]
struct Seen {
    number: u64,
    times: [(u64, Duration); Self::MOST_TIMES],
}

impl Seen {
    const MOST_TIMES: usize = 128;
}

impl Default for Seen {
    fn default() -> Self {
        Self {
            number: 0,
            times: [(0, Duration::ZERO); Self::MOST_TIMES],
        }
    }
}

impl Pace {
    /// Notes that the display took the picture with this number.
    pub fn shown(&self, number: u64) {
        self.tell();
        let mut shown = self.shown.lock();
        *shown = (*shown).max(number);
        self.shown_at
            .store(performance_counter(), Ordering::Relaxed);
        self.changed.notify_all();
    }

    pub(crate) fn last(&self) -> (u64, i64) {
        let shown = self.shown.lock();
        (*shown, self.shown_at.load(Ordering::Relaxed))
    }

    /// Notes that the picture with this number came on the screen, and when if
    /// that is known, or that it never will.
    pub fn seen(&self, number: u64, at: Option<Duration>) {
        let mut seen = self.seen.lock();
        seen.number = seen.number.max(number);
        if let Some(at) = at {
            crate::beat::note(at);
            seen.times[number as usize % Seen::MOST_TIMES] = (number, at);
        }
        self.appeared.notify_all();
    }

    /// Notes that the picture with this number will not be shown.
    pub fn never_shown(&self, number: u64) {
        self.shown(number);
        self.seen(number, None);
    }

    /// When a picture came on the screen.
    pub fn seen_at(&self, number: u64) -> Option<Duration> {
        let seen = self.seen.lock();
        let (known, at) = seen.times[number as usize % Seen::MOST_TIMES];
        (number != 0 && known == number).then_some(at)
    }

    /// Waits until a picture or a later one came on the screen, if one does so
    /// in time. That of a hidden window counts as seen after a while without
    /// any, as programs would stand still otherwise.
    pub fn wait_until_seen(&self, number: u64, deadline: Instant) -> bool {
        const HIDDEN_PAUSE: Duration = Duration::from_secs(1);
        let mut seen = self.seen.lock();
        while seen.number < number {
            let left = deadline.saturating_duration_since(Instant::now());
            if left.is_zero() {
                return false;
            }
            let before = seen.number;
            let (after, waited) = self.appeared.wait_timeout(seen, left.min(HIDDEN_PAUSE));
            seen = after;
            if waited.timed_out() && left > HIDDEN_PAUSE && seen.number == before {
                return true;
            }
        }
        true
    }

    /// Holds the program back after a picture, so that there are not more than
    /// the person wants.
    pub fn hold_back(&self) {
        let Some(limit) = preferences().frame_limit.filter(|limit| *limit > 0) else {
            return;
        };
        let interval = Duration::from_secs(1) / limit;
        let now = Instant::now();
        let due = {
            let mut next = self.next.lock();
            let due = next.unwrap_or(now);
            let is_behind = now.saturating_duration_since(due) >= interval;
            *next = Some(if is_behind { now } else { due } + interval);
            due
        };
        std::thread::sleep(due.saturating_duration_since(now));
    }

    fn tell(&self) {
        if let Some(event) = &*self.told.lock()
            && let Err(status) = event.set_event()
        {
            tracing::warn!(%status, "failed to tell of picture");
        }
    }

    /// Waits until the display took a picture; a hidden window's display
    /// takes none, so not for long.
    pub fn wait_for(&self, number: u64) {
        const HIDDEN_PAUSE: Duration = Duration::from_millis(100);
        self.wait_until(number, Instant::now() + HIDDEN_PAUSE);
    }

    /// Waits until the display took a picture, if it does so in time.
    pub fn wait_until(&self, number: u64, deadline: Instant) -> bool {
        let mut shown = self.shown.lock();
        while *shown < number {
            let left = deadline.saturating_duration_since(Instant::now());
            if left.is_zero() {
                return false;
            }
            shown = self.changed.wait_timeout(shown, left).0;
        }
        true
    }
}

/// A picture on its way to the screen. Whoever drops it gives the picture back
/// without the display having shown it.
#[derive(Debug)]
pub struct Frame {
    pub picture: Arc<Picture>,
    /// The point of the timeline at which the picture is finished.
    pub ready: u64,
    /// The point signaled when the display is done with it.
    pub free: u64,
    is_taken: bool,
    pub number: u64,
    pub pace: Arc<Pace>,
    pub coloring: Coloring,
    /// Whether the display may leave it out for a newer one.
    pub is_replaceable: bool,
    /// The left, upper, right and lower edge of the part that shows pictures
    /// rather than what the program painted, if that is not all.
    pub covered: Option<[i32; 4]>,
}

impl Frame {
    /// A picture that is finished at the first of two points of its timeline and
    /// has to be given back at the second.
    pub fn new(
        picture: Arc<Picture>,
        [ready, free]: [u64; 2],
        number: u64,
        pace: Arc<Pace>,
    ) -> Self {
        Self {
            picture,
            ready,
            free,
            is_taken: false,
            number,
            pace,
            coloring: Coloring::default(),
            is_replaceable: false,
            covered: None,
        }
    }

    /// Leaves it to the caller to have the picture given back.
    pub fn take(&mut self) {
        self.is_taken = true;
    }
}

impl Drop for Frame {
    fn drop(&mut self) {
        if self.is_taken {
            return;
        }
        self.pace.never_shown(self.number);
        let Some(shared) = shared() else {
            return;
        };
        let timeline = self.picture.timeline.get();
        let given_back =
            timeline.and_then(|timeline| shared.node.signal_shared(timeline, self.free));
        if let Err(error) = given_back {
            tracing::warn!("failed to give picture back: {error}");
        }
    }
}

pub(crate) const IMAGE_FORMAT: vk::Format = vk::Format::B8G8R8A8_UNORM;
const FIRST_IMAGES: usize = 3;
const MOST_IMAGES: usize = 6;

#[derive(Debug)]
struct Slot {
    picture: Arc<Picture>,
    exported: ExportedImage,
    view: vk::ImageView,
    finished: vk::Semaphore,
    timeline: Handle,
    point: u64,
}

#[derive(Debug)]
pub(crate) struct Pending {
    index: usize,
    before: Option<vk::Image>,
    pub(crate) image: vk::Image,
    pub(crate) view: vk::ImageView,
    pub(crate) finished: vk::Semaphore,
    pub(crate) extent: vk::Extent2D,
}

#[derive(Debug)]
pub(crate) struct Borrowed {
    pub(crate) image: vk::Image,
    pub(crate) format: vk::Format,
    pub(crate) space: ColorSpace,
    timeline: Handle,
    free: u64,
}

static BORROWING: RwLock<()> = RwLock::new(());

pub(crate) fn borrowing() -> RwLockReadGuard<'static, ()> {
    BORROWING.read()
}

#[derive(Debug)]
pub(crate) struct Swapchain {
    slots: Vec<Slot>,
    format: (vk::Format, u32),
    coloring: Coloring,
    is_stuck: bool,
    modifiers: Vec<u64>,
    extent: vk::Extent2D,
    pace: Arc<Pace>,
    number: u64,
    latest: Option<usize>,
    covered: Option<[i32; 4]>,
    is_drawn_to: bool,
}

struct Shared {
    node: RenderNode,
    all: Mutex<HashMap<Destination, Swapchain>>,
}

fn shared() -> Option<&'static Shared> {
    static SHARED: OnceLock<Option<Shared>> = OnceLock::new();
    SHARED
        .get_or_init(|| {
            let gpu = Gpu::current()?;
            let node = render_node_of(&gpu.instance, gpu.physical)?;
            let node = RenderNode::open(&node)
                .inspect_err(|error| tracing::error!("failed to open render node: {error}"))
                .ok()?;
            Some(Shared {
                node,
                all: Mutex::default(),
            })
        })
        .as_ref()
}

fn modifiers(device: &Device, format: vk::Format, wanted: &[u64]) -> Vec<u64> {
    let needed = vk::FormatFeatureFlags::BLIT_DST
        | vk::FormatFeatureFlags::COLOR_ATTACHMENT
        | vk::FormatFeatureFlags::SAMPLED_IMAGE
        | vk::FormatFeatureFlags::TRANSFER_DST
        | vk::FormatFeatureFlags::TRANSFER_SRC;
    let Gpu {
        instance, physical, ..
    } = device.gpu;
    let mut found = modifiers_of(instance, *physical, format, needed);
    found.retain(|modifier| wanted.contains(modifier));
    found
}

pub(crate) fn cover(to: Destination, part: Option<[i32; 4]>) {
    if let Some(shared) = shared()
        && let Some(swapchain) = shared.all.lock().get_mut(&to)
    {
        swapchain.covered = part;
    }
}

impl Slot {
    fn new(
        device: &Device,
        node: &RenderNode,
        extent: vk::Extent2D,
        (format, drm): (vk::Format, u32),
        modifiers: &[u64],
    ) -> Result<Self, Error> {
        static NEXT_KEY: AtomicU64 = AtomicU64::new(1);
        let raw = &device.raw;
        let maker = Maker {
            raw,
            memory_types: &device.gpu.memory,
        };
        let (exported, shared) = maker.image(&Wanted {
            extent,
            format,
            layer_count: 1,
            usage: vk::ImageUsageFlags::TRANSFER_DST
                | vk::ImageUsageFlags::TRANSFER_SRC
                | vk::ImageUsageFlags::COLOR_ATTACHMENT
                | vk::ImageUsageFlags::SAMPLED,
            flags: vk::ImageCreateFlags::empty(),
            view_formats: &[],
            modifiers,
        })?;
        let image = exported.image;
        let information = vk::ImageViewCreateInfo::default()
            .image(image)
            .view_type(vk::ImageViewType::TYPE_2D)
            .format(format)
            .subresource_range(COLOR);
        let view = unsafe { raw.create_image_view(&information)? };
        let mut export = vk::ExportSemaphoreCreateInfo::default()
            .handle_types(vk::ExternalSemaphoreHandleTypeFlags::SYNC_FD);
        let information = vk::SemaphoreCreateInfo::default().push_next(&mut export);
        let finished = unsafe { raw.create_semaphore(&information)? };
        let (timeline, timeline_file) = node.timeline()?;
        Ok(Self {
            picture: Arc::new(Picture {
                key: NEXT_KEY.fetch_add(1, Ordering::Relaxed),
                memory: shared.file,
                timeline: timeline_file.into(),
                width: extent.width,
                height: extent.height,
                format: drm,
                modifier: shared.modifier,
                planes: shared.planes,
            }),
            exported,
            view,
            finished,
            timeline,
            point: 0,
        })
    }

    fn destroy(self, device: &Device, node: &RenderNode) {
        unsafe {
            device.raw.destroy_semaphore(self.finished);
            device.raw.destroy_image_view(self.view);
        }
        self.exported.destroy(&device.raw);
        node.forget(self.timeline);
    }
}

impl Shared {
    fn retire(&self, device: &Device, swapchains: impl IntoIterator<Item = Swapchain>) {
        let mut slots = { swapchains.into_iter() }
            .flat_map(|swapchain| swapchain.slots)
            .peekable();
        if slots.peek().is_none() {
            return;
        }
        let _alone = BORROWING.write();
        device.wait_until_idle();
        for slot in slots {
            slot.destroy(device, &self.node);
        }
    }

    fn take_gone(&self) -> Vec<Swapchain> {
        let Some(screen) = screen() else {
            return Vec::new();
        };
        let mut known: Vec<_> = self.all.lock().keys().copied().collect();
        known.retain(
            |to| matches!(to, Destination::Window(window) if screen.size(*window).is_none()),
        );
        let mut all = self.all.lock();
        let is_gone = |to: &Destination, swapchain: &mut Swapchain| {
            known.contains(to) && !swapchain.is_drawn_to
        };
        all.extract_if(is_gone)
            .map(|(_, swapchain)| swapchain)
            .collect()
    }
}

impl Swapchain {
    fn new(
        device: &Device,
        node: &RenderNode,
        screen: &dyn Screen,
        extent: vk::Extent2D,
        space: ColorSpace,
        format: (vk::Format, u32),
    ) -> Result<Self, Error> {
        let modifiers = modifiers(device, format.0, &screen.modifiers(format.1));
        if modifiers.is_empty() {
            return Err(Error::NoGpu);
        }
        let slots = (0..FIRST_IMAGES)
            .map(|_| Slot::new(device, node, extent, format, &modifiers))
            .collect::<Result<_, _>>()?;
        Ok(Self {
            slots,
            format,
            coloring: Coloring {
                space,
                mastering: None,
            },
            is_stuck: false,
            modifiers,
            extent,
            pace: Arc::default(),
            number: 0,
            latest: None,
            covered: None,
            is_drawn_to: false,
        })
    }

    fn frame(&self, index: usize, points: [u64; 2]) -> Frame {
        let picture = self.slots[index].picture.clone();
        let mut frame = Frame::new(picture, points, self.number, self.pace.clone());
        frame.coloring = self.coloring;
        frame.covered = self.covered;
        frame
    }

    fn free_slot(&mut self, device: &Device, node: &RenderNode) -> Result<usize, Error> {
        const PATIENCE: Duration = Duration::from_secs(1);
        const LITTLE_PATIENCE: Duration = Duration::from_millis(100);
        let (latest, others): (Vec<_>, Vec<_>) = self
            .slots
            .iter()
            .enumerate()
            .partition(|(index, _)| self.latest == Some(*index));
        for (index, slot) in others.into_iter().chain(latest) {
            if slot.point == 0 || node.is_signaled(slot.timeline, slot.point)? {
                self.is_stuck = false;
                return Ok(index);
            }
        }
        if self.slots.len() < MOST_IMAGES {
            let slot = Slot::new(device, node, self.extent, self.format, &self.modifiers)?;
            self.slots.push(slot);
            return Ok(self.slots.len() - 1);
        }
        let timelines: Vec<_> = self.slots.iter().map(|slot| slot.timeline).collect();
        let points: Vec<_> = self.slots.iter().map(|slot| slot.point).collect();
        let patience = if self.is_stuck {
            LITTLE_PATIENCE
        } else {
            PATIENCE
        };
        let ready = node.first_ready(&timelines, &points, Instant::now() + patience)?;
        self.is_stuck = ready.is_none();
        ready.ok_or(Error::Call(vk::Result::TIMEOUT))
    }
}

pub(crate) fn begin(
    device: &'static Device,
    to: Destination,
    extent: vk::Extent2D,
) -> Result<Pending, Error> {
    begin_colored(device, to, extent, Coloring::default(), true)
}

pub(crate) fn begin_with(
    device: &'static Device,
    to: Destination,
    extent: vk::Extent2D,
    coloring: Coloring,
    has_alpha: bool,
) -> Result<Option<Pending>, Error> {
    match begin_colored(device, to, extent, coloring, has_alpha) {
        Ok(pending) => Ok(Some(pending)),
        Err(Error::NoGpu) => Ok(None),
        Err(Error::Call(vk::Result::TIMEOUT)) => {
            tracing::debug!(?to, "display gives no picture back");
            Ok(None)
        }
        Err(error) => Err(error),
    }
}

fn begin_colored(
    device: &'static Device,
    to: Destination,
    extent: vk::Extent2D,
    coloring: Coloring,
    has_alpha: bool,
) -> Result<Pending, Error> {
    let screen = screen().ok_or(Error::NoGpu)?;
    let is_translucent = to.is_translucent(screen, has_alpha);
    let format_in = |space: ColorSpace| {
        let (format, [opaque, translucent]) = space.format();
        (format, if is_translucent { translucent } else { opaque })
    };
    let is_taken =
        |space: ColorSpace| screen.takes(space) && !screen.modifiers(format_in(space).1).is_empty();
    let coloring = if coloring.space == ColorSpace::Srgb || is_taken(coloring.space) {
        coloring
    } else {
        Coloring::default()
    };
    let shared = shared().ok_or(Error::NoGpu)?;
    let format = format_in(coloring.space);
    let is_same = shared.all.lock().get(&to).is_some_and(|swapchain| {
        swapchain.extent == extent
            && swapchain.coloring.space == coloring.space
            && swapchain.format == format
    });
    if !is_same {
        let node = &shared.node;
        let fresh = Swapchain::new(device, node, screen, extent, coloring.space, format)?;
        let mut old = shared.take_gone();
        old.extend(shared.all.lock().insert(to, fresh));
        shared.retire(device, old);
    }
    let mut all = shared.all.lock();
    let swapchain = all.get_mut(&to).ok_or(Error::NoGpu)?;
    swapchain.coloring = coloring;
    let index = swapchain.free_slot(device, &shared.node)?;
    swapchain.is_drawn_to = true;
    let slot = &swapchain.slots[index];
    let latest = swapchain.latest.filter(|latest| *latest != index);
    Ok(Pending {
        index,
        before: latest.map(|latest| swapchain.slots[latest].exported.image),
        image: slot.exported.image,
        view: slot.view,
        finished: slot.finished,
        extent,
    })
}

pub(crate) fn finish(
    device: &Device,
    to: Destination,
    pending: &Pending,
    borrowed: &[Borrowed],
) -> Result<Frame, Error> {
    let request = vk::SemaphoreGetFdInfoKHR::default()
        .semaphore(pending.finished)
        .handle_type(vk::ExternalSemaphoreHandleTypeFlags::SYNC_FD);
    let fence = unsafe { device.raw.get_semaphore_fd(&request)? };
    let fence = (fence >= 0).then(|| unsafe { OwnedFd::from_raw_fd(fence) });
    finish_after(to, pending.index, fence.as_ref(), borrowed)
}

fn finish_after(
    to: Destination,
    index: usize,
    fence: Option<&OwnedFd>,
    borrowed: &[Borrowed],
) -> Result<Frame, Error> {
    let shared = shared().ok_or(Error::NoGpu)?;
    let signal = |timeline, point| match fence {
        Some(fence) => shared.node.signal_after(timeline, point, fence.as_fd()),
        None => shared.node.signal(timeline, point),
    };
    for Borrowed { timeline, free, .. } in borrowed {
        signal(*timeline, *free)?;
    }
    let mut all = shared.all.lock();
    let swapchain = all.get_mut(&to).ok_or(Error::NoGpu)?;
    swapchain.number += 1;
    swapchain.latest = Some(index);
    swapchain.is_drawn_to = false;
    let slot = &mut swapchain.slots[index];
    let (ready, free) = (slot.point + 1, slot.point + 2);
    slot.point = free;
    signal(slot.timeline, ready)?;
    Ok(swapchain.frame(index, [ready, free]))
}

pub(crate) fn show(device: &Device, shown: &Shown, pending: &Pending) -> Result<(), Error> {
    let frame = finish(device, shown.to, pending, &[])?;
    frame.pace.told.lock().clone_from(&shown.consumed);
    tracing::trace!(frame.number, coloring = ?frame.coloring, "picture shown");
    shown.send(&frame.pace, frame.number);
    let waits = shown.interval > 0;
    crate::latency::show(&frame.pace, frame.number, waits);
    hand_on(shown.to, frame, waits);
    Ok(())
}

fn hand_on(to: Destination, mut frame: Frame, waits: bool) {
    frame.is_replaceable = !waits;
    let pace = frame.pace.clone();
    let number = frame.number;
    if !to.show(frame) {
        return;
    }
    if waits {
        pace.wait_for(number.saturating_sub(1));
    }
    pace.hold_back();
}

/// A picture for the next frame of a window, for others to draw into.
#[derive(Debug)]
pub struct NextPicture {
    to: Destination,
    index: usize,
    pub picture: Arc<Picture>,
}

impl NextPicture {
    /// Takes a picture as large as asked for that the display does not read.
    #[must_use]
    pub fn take(window: u64, [width, height]: [u32; 2]) -> Option<Self> {
        let to = Destination::Window(window);
        let extent = vk::Extent2D { width, height };
        let index = begin(Device::current()?, to, extent)
            .inspect_err(|error| tracing::warn!("no picture for window: {error}"))
            .ok()?
            .index;
        let all = shared()?.all.lock();
        Some(Self {
            to,
            index,
            picture: all.get(&to)?.slots.get(index)?.picture.clone(),
        })
    }

    /// Shows the picture once `finished` says that it is, or at once, and if
    /// it `waits`, until the display took the one before.
    pub fn show(self, finished: Option<&OwnedFd>, waits: bool) {
        match finish_after(self.to, self.index, finished, &[]) {
            Ok(frame) => hand_on(self.to, frame, waits),
            Err(error) => tracing::warn!("failed to show picture: {error}"),
        }
    }
}

/// The file of the render node everything is drawn with.
#[must_use]
pub fn render_node() -> Option<PathBuf> {
    let gpu = Gpu::current()?;
    render_node_of(&gpu.instance, gpu.physical)
}

pub(crate) fn latest(to: Destination) -> Option<Frame> {
    let shared = shared()?;
    let mut all = shared.all.lock();
    let swapchain = all.get_mut(&to)?;
    let index = swapchain.latest?;
    swapchain.number += 1;
    let slot = &mut swapchain.slots[index];
    let (ready, free) = (slot.point + 1, slot.point + 2);
    slot.point = free;
    shared
        .node
        .signal(slot.timeline, ready)
        .inspect_err(|error| tracing::warn!("failed to show picture again: {error}"))
        .ok()?;
    Some(swapchain.frame(index, [ready, free]))
}

pub(crate) fn borrow(to: Destination) -> Option<Borrowed> {
    const PATIENCE: Duration = Duration::from_secs(1);
    let shared = shared()?;
    let mut frame = latest(to)?;
    let (image, timeline) = {
        let all = shared.all.lock();
        let slots = &all.get(&to)?.slots;
        let slot = slots
            .iter()
            .find(|slot| Arc::ptr_eq(&slot.picture, &frame.picture))?;
        (slot.exported.image, slot.timeline)
    };
    shared
        .node
        .first_ready(&[timeline], &[frame.ready], Instant::now() + PATIENCE)
        .inspect_err(|error| tracing::warn!("failed to wait for picture: {error}"))
        .ok()??;
    frame.take();
    Some(Borrowed {
        image,
        format: frame.coloring.space.format().0,
        space: frame.coloring.space,
        timeline,
        free: frame.free,
    })
}

pub(crate) fn give_back(borrowed: &[Borrowed]) {
    let Some(shared) = shared() else {
        return;
    };
    for Borrowed { timeline, free, .. } in borrowed {
        if let Err(error) = shared.node.signal(*timeline, *free) {
            tracing::warn!("failed to give picture back: {error}");
        }
    }
}

pub(crate) fn extent(to: Destination) -> Option<[u32; 2]> {
    let all = shared()?.all.lock();
    let extent = all.get(&to)?.extent;
    Some([extent.width, extent.height])
}

pub(crate) fn forget(device: &Device, to: Destination) {
    let Some(shared) = shared() else {
        return;
    };
    let old = shared.all.lock().remove(&to);
    shared.retire(device, old);
}

pub(crate) fn refresh_rate() -> u32 {
    const USUAL: u32 = 60_000;
    const LEAST: u32 = 1000;
    screen().map_or(USUAL, |screen| screen.mode().refresh.max(LEAST))
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Place {
    pub(crate) source: [i32; 4],
    pub(crate) target: [i32; 4],
}

#[derive(Clone, Debug, Default)]
pub(crate) struct Changes {
    pub(crate) drawn: Vec<[i32; 4]>,
    pub(crate) moved: Option<Place>,
}

impl Place {
    pub(crate) fn whole(extent: vk::Extent2D) -> Self {
        let whole = [0, 0, extent.width as i32, extent.height as i32];
        Self {
            source: whole,
            target: whole,
        }
    }
}

#[derive(Clone, Copy, Debug)]
pub(crate) struct Placement {
    place: Place,
    covered: Covered,
}

impl Placement {
    pub(crate) fn in_window(window: u64, place: Place) -> Option<Self> {
        let covered = screen()?.cover(window, place.target)?;
        (!covered.size.contains(&0)).then_some(Self { place, covered })
    }

    pub(crate) fn alone(place: Place) -> Option<Self> {
        let [left, top, right, bottom] = place.target;
        let size = [right - left, bottom - top].map(|side| side.max(0) as u32);
        let covered = Covered { size, part: None };
        (!size.contains(&0)).then_some(Self { place, covered })
    }

    pub(crate) fn covered(&self) -> Option<[i32; 4]> {
        self.covered.part
    }

    pub(crate) fn settle(&self, extent: vk::Extent2D) -> (vk::Extent2D, Place) {
        let whole = Place::whole(extent);
        let [width, height] = self.covered.size;
        let [left, top, right, bottom] = self.place.target;
        let covers = left <= 0 && top <= 0 && right >= width as i32 && bottom >= height as i32;
        if covers && self.place.source == whole.source {
            (extent, whole)
        } else {
            (vk::Extent2D { width, height }, self.place)
        }
    }
}

pub(crate) const GENERAL: vk::ImageLayout = vk::ImageLayout::GENERAL;

pub(crate) const COLOR: vk::ImageSubresourceRange = vk::ImageSubresourceRange {
    aspect_mask: vk::ImageAspectFlags::COLOR,
    base_mip_level: 0,
    level_count: 1,
    base_array_layer: 0,
    layer_count: 1,
};

fn corners([left, top, right, bottom]: [i32; 4]) -> [vk::Offset3D; 2] {
    [
        vk::Offset3D {
            x: left,
            y: top,
            z: 0,
        },
        vk::Offset3D {
            x: right,
            y: bottom,
            z: 1,
        },
    ]
}

fn within(place: Place, extent: vk::Extent2D) -> Option<Place> {
    let Place { source, target } = place;
    let most = [extent.width as i32, extent.height as i32];
    let (mut new_source, mut new_target) = (source, target);
    for axis in 0..2 {
        let (first, last) = (target[axis], target[axis + 2]);
        let len = last - first;
        let source_len = source[axis + 2] - source[axis];
        if len <= 0 || source_len <= 0 {
            return None;
        }
        let kept = (first.max(0), last.min(most[axis]));
        if kept.1 <= kept.0 {
            return None;
        }
        let scaled = |at: i32| {
            let at = i64::from(at - first) * i64::from(source_len) / i64::from(len);
            source[axis] + at as i32
        };
        (new_target[axis], new_target[axis + 2]) = kept;
        (new_source[axis], new_source[axis + 2]) = (scaled(kept.0), scaled(kept.1));
    }
    Some(Place {
        source: new_source,
        target: new_target,
    })
}

fn blit(
    raw: &rikka_vulkan::Device,
    commands: vk::CommandBuffer,
    (from, layer): (vk::Image, u32),
    to: vk::Image,
    places: &[Place],
) {
    let layers = vk::ImageSubresourceLayers::default()
        .aspect_mask(vk::ImageAspectFlags::COLOR)
        .layer_count(1);
    for place in places {
        let blits = [vk::ImageBlit {
            src_subresource: layers.base_array_layer(layer),
            src_offsets: corners(place.source),
            dst_subresource: layers,
            dst_offsets: corners(place.target),
        }];
        let size = |[left, top, right, bottom]: [i32; 4]| (right - left, bottom - top);
        let filter = if size(place.source) == size(place.target) {
            vk::Filter::NEAREST
        } else {
            vk::Filter::LINEAR
        };
        unsafe { raw.cmd_blit_image(commands, from, GENERAL, to, GENERAL, &blits, filter) };
    }
}

pub(crate) fn copy_into(
    raw: &rikka_vulkan::Device,
    commands: vk::CommandBuffer,
    (source, layer): (vk::Image, u32),
    place: Place,
    changes: &Changes,
    pending: &Pending,
    family: u32,
) {
    paint_into(
        raw,
        commands,
        place,
        changes,
        pending,
        family,
        COPYING,
        |places| {
            blit(raw, commands, (source, layer), pending.image, places);
        },
    );
}

type Painting = (vk::PipelineStageFlags2, vk::AccessFlags2);

const COPYING: Painting = (
    vk::PipelineStageFlags2::ALL_TRANSFER,
    vk::AccessFlags2::TRANSFER_WRITE,
);
pub(crate) const DRAWING: Painting = (
    vk::PipelineStageFlags2::COLOR_ATTACHMENT_OUTPUT,
    vk::AccessFlags2::COLOR_ATTACHMENT_WRITE,
);

#[allow(clippy::too_many_arguments)]
pub(crate) fn paint_into(
    raw: &rikka_vulkan::Device,
    commands: vk::CommandBuffer,
    place: Place,
    changes: &Changes,
    pending: &Pending,
    family: u32,
    (stages, accesses): Painting,
    paint: impl FnOnce(&[Place]),
) {
    let layers = vk::ImageSubresourceLayers::default()
        .aspect_mask(vk::ImageAspectFlags::COLOR)
        .layer_count(1);
    let (copies, writes) = COPYING;
    let taken = vk::ImageMemoryBarrier2::default()
        .dst_stage_mask(copies | stages)
        .dst_access_mask(writes | accesses)
        .old_layout(vk::ImageLayout::UNDEFINED)
        .new_layout(GENERAL)
        .src_queue_family_index(vk::QUEUE_FAMILY_IGNORED)
        .dst_queue_family_index(vk::QUEUE_FAMILY_IGNORED)
        .image(pending.image)
        .subresource_range(COLOR);
    let kept = vk::ImageMemoryBarrier2::default()
        .src_stage_mask(copies)
        .src_access_mask(writes)
        .dst_stage_mask(copies | stages)
        .dst_access_mask(writes | accesses)
        .old_layout(GENERAL)
        .new_layout(GENERAL)
        .src_queue_family_index(vk::QUEUE_FAMILY_IGNORED)
        .dst_queue_family_index(vk::QUEUE_FAMILY_IGNORED)
        .image(pending.image)
        .subresource_range(COLOR);
    let given = vk::ImageMemoryBarrier2::default()
        .src_stage_mask(stages)
        .src_access_mask(accesses)
        .old_layout(GENERAL)
        .new_layout(GENERAL)
        .src_queue_family_index(family)
        .dst_queue_family_index(vk::QUEUE_FAMILY_FOREIGN_EXT)
        .image(pending.image)
        .subresource_range(COLOR);
    let barrier = |barrier: vk::ImageMemoryBarrier2<'_>| {
        let barriers = [barrier];
        let dependency = vk::DependencyInfo::default().image_memory_barriers(&barriers);
        unsafe { raw.cmd_pipeline_barrier2(commands, &dependency) };
    };
    barrier(taken);
    let window = Place::whole(pending.extent);
    let is_partial = place == window && pending.before.is_some() && !changes.drawn.is_empty();
    if is_partial || place.target != window.target {
        match pending.before {
            Some(before) => {
                let copies = [vk::ImageCopy {
                    src_subresource: layers,
                    dst_subresource: layers,
                    extent: volume_of(pending.extent),
                    ..vk::ImageCopy::default()
                }];
                unsafe {
                    raw.cmd_copy_image(commands, before, GENERAL, pending.image, GENERAL, &copies);
                }
                let moved = changes.moved.filter(|_| is_partial);
                if let Some(moved) = moved.and_then(|moved| within(moved, pending.extent)) {
                    barrier(kept);
                    blit(raw, commands, (before, 0), pending.image, &[moved]);
                }
            }
            None => {
                let black = vk::ClearColorValue::default();
                unsafe {
                    raw.cmd_clear_color_image(commands, pending.image, GENERAL, &black, &[COLOR]);
                }
            }
        }
        barrier(kept);
    }
    let places: Vec<_> = if is_partial {
        let areas = changes.drawn.iter().map(|area| Place {
            source: *area,
            target: *area,
        });
        areas.collect()
    } else {
        vec![place]
    };
    let places = places.into_iter();
    let places: Vec<_> = places
        .filter_map(|place| within(place, pending.extent))
        .collect();
    paint(&places);
    barrier(given);
}
