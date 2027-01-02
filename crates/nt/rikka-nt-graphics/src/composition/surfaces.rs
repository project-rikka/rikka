use std::collections::{HashMap, VecDeque};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, Ordering};

use rikka_nt_abi::{Handle, NtStatus};
use rikka_nt_kernel::subsystem::{
    DONE, ObjectRef, Reply, User, performance_counter_at, process_id, windows_build,
};
use rikka_nt_motion::Way;
use rikka_sync::Mutex;
use rikka_vulkan::vk;

use super::canvas::{Canvas, Original};
use super::flips::{self, Kept};
use crate::color::{ColorSpace, Coloring, Mastering};
use crate::fences::{self, Fence};
use crate::gpu::{Device, Error, Timeline};
use crate::kmt::structures;
use crate::latency;
use crate::swapchain::{self, Changes, Destination, Pace, Place, Placement};

const KIND: &str = "CompositionSurface";
const IS_OPAQUE: u32 = 3;
const UNMOVED: [f32; 6] = [1.0, 0.0, 0.0, 1.0, 0.0, 0.0];

#[derive(Debug)]
pub(crate) struct Surface {
    number: u32,
    is_translucent: AtomicBool,
    way: Mutex<[f32; 6]>,
    window: AtomicU64,
    binding: Mutex<Binding>,
    history: Arc<History>,
    pub(super) canvas: Canvas,
}

impl Surface {
    pub(super) fn new() -> Self {
        const IS_SURFACE: u32 = 1 << 31;
        const OWN_BITS: u32 = 16;
        static LAST: AtomicU32 = AtomicU32::new(0);
        let own = LAST.fetch_add(1, Ordering::Relaxed) & ((1 << OWN_BITS) - 1);
        Self {
            number: IS_SURFACE | process_id() << OWN_BITS | own,
            is_translucent: AtomicBool::new(true),
            way: Mutex::new(UNMOVED),
            window: AtomicU64::new(0),
            binding: Mutex::default(),
            history: Arc::default(),
            canvas: Canvas::default(),
        }
    }

    pub(super) fn is_opaque(&self) -> bool {
        !self.is_translucent.load(Ordering::Relaxed)
    }

    pub(super) fn look(&self, alpha: u32, way: [f32; 6]) {
        self.is_translucent
            .store(alpha != IS_OPAQUE, Ordering::Relaxed);
        *self.way.lock() = way;
    }

    pub(super) fn own_way(&self) -> Option<Way> {
        let way = *self.way.lock();
        (way != UNMOVED).then(|| Way::flat(way))
    }

    pub(super) fn number(&self) -> u32 {
        self.number
    }

    pub(super) fn destination(&self) -> Destination {
        Destination::Surface {
            number: self.number,
            is_translucent: self.is_translucent.load(Ordering::Relaxed),
        }
    }
}

impl Drop for Surface {
    fn drop(&mut self) {
        if let Some(device) = Device::current() {
            super::abroad::forget(self.number);
            swapchain::forget(device, self.destination());
            self.canvas.clear(device);
        }
    }
}

pub(crate) fn create(
    access: u32,
    _flags: u32,
    handle: User<Handle>,
    _a: u32,
    _b: u64,
    _c: u64,
) -> Reply {
    let surface = ObjectRef::new(KIND, Arc::new(Surface::new()));
    handle.write(surface.open(access))?;
    DONE
}

#[derive(Debug, Default)]
struct History {
    count: AtomicU32,
    sent: Mutex<VecDeque<(u32, Arc<Pace>, u64)>>,
    seen: Mutex<(u32, i64)>,
}

impl History {
    fn note(&self) {
        self.count.fetch_add(1, Ordering::Release);
    }

    fn send(&self, pace: &Arc<Pace>, number: u64) {
        const MOST: usize = 32;
        let count = self.count.load(Ordering::Relaxed) + 1;
        let mut sent = self.sent.lock();
        if sent.len() == MOST {
            sent.pop_front();
        }
        sent.push_back((count, pace.clone(), number));
    }

    fn latest(&self) -> (u32, i64) {
        let mut sent = self.sent.lock();
        let at = { sent.iter().enumerate().rev() }
            .find_map(|(index, (_, pace, number))| Some((index, pace.seen_at(*number)?)));
        let mut seen = self.seen.lock();
        if let Some((index, at)) = at {
            let count = sent[index].0;
            sent.drain(..=index);
            *seen = (count, performance_counter_at(at.as_nanos() as u64));
        }
        *seen
    }
}

#[derive(Clone, Debug, Default)]
struct Binding {
    history: Option<Arc<History>>,
    freed: Option<Arc<Fence>>,
    lead: Option<ObjectRef>,
}

static BINDINGS: Mutex<Option<HashMap<u64, Binding>>> = Mutex::new(None);

structures! {
    Bound {
        window: u64,
        lead: Handle,
        freed: Handle,
    }
}

pub(super) fn surface_behind(handle: Handle) -> Result<Arc<Surface>, NtStatus> {
    ObjectRef::from_handle(handle)?
        .downcast::<Surface>()
        .ok_or(NtStatus::OBJECT_TYPE_MISMATCH)
}

pub(crate) fn bind(
    surface: Handle,
    buffer_count: u32,
    is_flipped: u32,
    _flags: u32,
    description: User<u8>,
    identifier: User<u64>,
) -> Reply {
    const FIRST_BINDING: u64 = 1;
    const ALPHA_AT: usize = 0x10;
    const BOUND_AT: usize = 0x488;
    let surface = surface_behind(surface)?;
    let bound: Bound = description.byte_offset(BOUND_AT).cast().read()?;
    let alpha: u32 = description.byte_offset(ALPHA_AT).cast().read()?;
    tracing::debug!(buffer_count, is_flipped, alpha, ?bound, "swap chain bound");
    let object = |handle: Handle| ObjectRef::from_handle(handle).ok();
    let binding = Binding {
        history: Some(surface.history.clone()),
        freed: object(bound.freed).and_then(|shared| fences::shared(&shared)),
        lead: object(bound.lead),
    };
    surface.window.store(bound.window, Ordering::Relaxed);
    if bound.window == 0 {
        surface
            .is_translucent
            .store(alpha != IS_OPAQUE, Ordering::Relaxed);
        *surface.binding.lock() = binding;
    } else {
        BINDINGS
            .lock()
            .get_or_insert_default()
            .insert(bound.window, binding);
    }
    if let Some(identifier) = identifier.given() {
        identifier.write(FIRST_BINDING)?;
    }
    DONE
}

#[derive(Debug)]
pub(crate) struct Shown {
    pub(crate) to: Destination,
    pub(crate) has_alpha: bool,
    pub(crate) interval: u32,
    pub(crate) consumed: Option<ObjectRef>,
    pub(crate) placement: Option<Placement>,
    color_space: u32,
    mastering: Option<Mastering>,
    pub(crate) changes: Changes,
    pub(crate) frame: Option<latency::Presented>,
    freed: Option<(Arc<Fence>, u64)>,
    lead: Option<ObjectRef>,
    history: Option<Arc<History>>,
    _kept: Option<Kept>,
}

impl Shown {
    pub(super) fn of_texture(
        surface: &Surface,
        source: Option<[i32; 4]>,
        color_space: u32,
        kept: Kept,
    ) -> Self {
        let placement = source.and_then(|[left, top, right, bottom]| {
            Placement::alone(Place {
                source: [left, top, right, bottom],
                target: [0, 0, right - left, bottom - top],
            })
        });
        Self {
            to: surface.destination(),
            has_alpha: true,
            interval: 0,
            consumed: None,
            placement,
            color_space,
            mastering: None,
            changes: Changes::default(),
            frame: latency::present(),
            freed: None,
            lead: None,
            history: Some(surface.history.clone()),
            _kept: Some(kept),
        }
    }

    pub(crate) fn coloring(&self, format: vk::Format) -> Coloring {
        let space = ColorSpace::of(self.color_space, format);
        Coloring {
            space,
            mastering: self.mastering.filter(|_| space == ColorSpace::Hdr10),
        }
    }

    pub(crate) fn send(&self, pace: &Arc<Pace>, number: u64) {
        if let Some(history) = &self.history {
            history.send(pace, number);
        }
    }

    pub(crate) fn freed(&self) -> Option<(Arc<Fence>, u64)> {
        self.freed.clone()
    }

    pub(crate) fn finish(self) {
        if let Some(history) = &self.history {
            history.note();
        }
        let Some(lead) = self.lead else {
            return;
        };
        let done = match self.freed {
            Some((fence, value)) => fences::release_at(fence, value, lead),
            None => lead.release_semaphore(),
        };
        if let Err(status) = done {
            tracing::warn!(%status, "failed to let swap chain go on");
        }
    }
}

#[derive(Clone, Debug)]
pub(crate) struct Update {
    surface: Arc<Surface>,
    area: [i32; 4],
    number: u64,
}

impl Update {
    pub(crate) fn copy(
        &self,
        device: &Device,
        commands: vk::CommandBuffer,
        original: &Original,
    ) -> Result<(), Error> {
        self.surface
            .canvas
            .copy(device, commands, original, self.area)
    }

    pub(crate) fn written_in(&self, timeline: &Arc<Timeline>, count: u64) {
        self.surface.canvas.written_in(timeline, count);
    }

    pub(crate) fn finish(&self) {
        self.surface.canvas.arrive(self.number);
    }
}

#[derive(Debug)]
struct Token {
    updates: Vec<(usize, Update)>,
}

structures! {
    RawUpdate {
        surface: Handle,
        area: [i32; 4],
    }
}

pub(crate) fn create_token(
    updates: User<RawUpdate>,
    count: u32,
    buffer_count: u32,
    _value: User<u64>,
    _fence: User<Handle>,
    token: User<Handle>,
) -> Reply {
    const ALL_ACCESS: u32 = 0x001f_0003;
    let mut pictures: Vec<u32> = Vec::new();
    let mut found = Vec::new();
    for index in 0..count as usize {
        let RawUpdate { surface, area } = updates.at(index).read()?;
        let surface = surface_behind(surface)?;
        let known = pictures.iter().position(|known| *known == surface.number);
        let picture = known.unwrap_or_else(|| {
            pictures.push(surface.number);
            pictures.len() - 1
        });
        found.push((picture, surface, area));
    }
    tracing::trace!(?found, buffer_count, "contents for visuals");
    let updates = found
        .into_iter()
        .map(|(picture, surface, area)| {
            let number = surface.canvas.announce();
            let update = Update {
                surface,
                area,
                number,
            };
            (picture, update)
        })
        .collect();
    let made = ObjectRef::new("CompositionToken", Arc::new(Token { updates }));
    token.write(made.open(ALL_ACCESS))?;
    DONE
}

#[derive(Clone, Copy, Debug)]
#[repr(C)]
pub(crate) struct Statistics {
    unknown: u32,
    mode: u32,
    durations: [u32; 2],
    duration: u32,
    padding: u32,
    present_count: u32,
    refresh_counts: [u32; 2],
    more_padding: u32,
    time: i64,
    gpu_time: i64,
    flip: u32,
    end_padding: u32,
}

#[derive(Clone, Copy, Debug)]
#[repr(C)]
struct Composed {
    composition: u64,
    present: u32,
    padding: u32,
}

unsafe impl rikka_nt_abi::Plain for Statistics {}
unsafe impl rikka_nt_abi::Plain for Composed {}

const _: () = assert!(size_of::<Statistics>() == 0x40);
const _: () = assert!(size_of::<Composed>() == 0x10);

pub(crate) fn statistics(surface: Handle, to: User<Statistics>) -> Reply {
    const FIRST_WITH_COMPOSED: u16 = 26300;
    let (present_count, last) = surface_behind(surface)?.history.latest();
    to.write(Statistics {
        unknown: 0,
        mode: 0,
        durations: [0; 2],
        duration: 0,
        padding: 0,
        present_count,
        refresh_counts: [crate::beat::count_at(last); 2],
        more_padding: 0,
        time: last,
        gpu_time: 0,
        flip: 0,
        end_padding: 0,
    })?;
    if windows_build() >= FIRST_WITH_COMPOSED {
        to.at(1).cast().write(Composed {
            composition: 0,
            present: 0,
            padding: 0,
        })?;
    }
    DONE
}

pub(crate) fn note_present(surface: Handle, _present: u64) -> Reply {
    surface_behind(surface)?;
    DONE
}

pub(crate) fn unbind(_surface: Handle, _binding: u64) -> Reply {
    DONE
}

structures! {
    Present {
        context: u32,
        padding: u32,
        window: u64,
        display: u32,
        source: u32,
        target: u32,
        color: u32,
        target_area: [i32; 4],
        source_area: [i32; 4],
        part_count: u32,
        more_padding: u32,
        parts: u64,
        count: u32,
        interval: u32,
        flags: u32,
        context_count: u32,
        contexts: [u32; 64],
        lead: Handle,
        model: u32,
        token_len: u32,
        binding: u64,
        number: u64,
        surface: u64,
        token_context: u64,
        token_display: u32,
        buffer: u32,
        lead_name: u64,
        token_interval: u32,
        token_flags: u32,
    }
}

const FLIPS: u32 = 2;
const CONTENTS: u32 = 7;
const COPIES: u32 = 3;

fn copy_event(number: u64) -> Option<ObjectRef> {
    if number == 0 {
        return None;
    }
    let name = format!("\\Sessions\\1\\BaseNamedObjects\\DwmDxBltEvent_{number:x}");
    ObjectRef::named(&name)
        .inspect_err(|status| tracing::debug!(%status, name, "no event for copies"))
        .ok()
}

const COLOR_SPACE_AT: usize = 1168;

fn mastering(
    request: User<u8>,
    flags: u32,
    to: Destination,
) -> Result<Option<Mastering>, NtStatus> {
    const HAS_CHANGED: u32 = 1 << 6;
    const KIND_AT: usize = 520;
    const HDR10: u32 = 1;
    static KNOWN: Mutex<Option<HashMap<Destination, Mastering>>> = Mutex::new(None);
    let mut known = KNOWN.lock();
    let known = known.get_or_insert_default();
    if flags & HAS_CHANGED != 0 {
        let at = request.byte_offset(KIND_AT);
        if at.cast::<u32>().read()? == HDR10 {
            let given = at.byte_offset(4);
            let primaries = given.cast::<[u16; 8]>().read()?;
            let [brightest, darkest] = given.byte_offset(16).cast::<[u32; 2]>().read()?;
            let [brightest_pixel, brightest_picture] =
                given.byte_offset(24).cast::<[u16; 2]>().read()?;
            let (primaries, _) = primaries.as_chunks();
            known.insert(
                to,
                Mastering {
                    primaries: [primaries[0], primaries[1], primaries[2], primaries[3]],
                    brightest,
                    darkest,
                    brightest_pixel,
                    brightest_picture,
                },
            );
        } else {
            known.remove(&to);
        }
    }
    Ok(known.get(&to).copied())
}

fn changes(request: User<u8>) -> Result<Changes, NtStatus> {
    const MOVED_AT: usize = 456;
    const DRAWN_AT: usize = 1172;
    const MOST_AREAS: u32 = 16;
    let [left, top, right, bottom, x, y] =
        request.byte_offset(MOVED_AT).cast::<[i32; 6]>().read()?;
    let count = request.byte_offset(DRAWN_AT).cast::<u32>().read()?;
    let areas = request.byte_offset(DRAWN_AT + 4).cast::<[i32; 4]>();
    let moved = Place {
        source: [left - x, top - y, right - x, bottom - y],
        target: [left, top, right, bottom],
    };
    Ok(Changes {
        drawn: areas.read_all(count.min(MOST_AREAS) as usize)?,
        moved: (left < right && top < bottom).then_some(moved),
    })
}

structures! {
    PresentTextures {
        synchronization: u32,
        device: u32,
        value: u64,
        model: u32,
        token_len: u32,
        binding: u64,
        token: Handle,
    }
}

pub(crate) fn present_textures(request: User<PresentTextures>) -> Reply {
    const TEXTURES: u32 = 9;
    let asked = request.read()?;
    tracing::trace!(?asked, "present of textures");
    if asked.model != TEXTURES {
        return Err(NtStatus::NOT_SUPPORTED);
    }
    let drawn = fences::by_name(asked.synchronization).map(|fence| (fence, asked.value));
    ObjectRef::from_handle(asked.token)?
        .downcast::<flips::Token>()
        .ok_or(NtStatus::OBJECT_TYPE_MISMATCH)?
        .show(drawn.as_ref());
    DONE
}

pub(crate) fn present(request: User<Present>) -> Reply {
    const HAS_AREAS: u32 = 1 << 6 | 1 << 7;
    let asked = request.read()?;
    tracing::trace!(
        asked.source,
        asked.model,
        asked.number,
        asked.surface,
        asked.window,
        asked.interval,
        flags = asked.token_flags,
        areas = ?(asked.flags & HAS_AREAS != 0).then_some([asked.source_area, asked.target_area]),
        "present"
    );
    if asked.model == CONTENTS {
        let token = ObjectRef::from_handle(Handle(asked.number))?;
        let token = token.downcast::<Token>();
        let token = token.ok_or(NtStatus::OBJECT_TYPE_MISMATCH)?;
        crate::driver::update_presented(token.updates.clone());
        return DONE;
    }
    let is_flipped = asked.model == FLIPS;
    let asks_for_wait = !asked.lead.is_null();
    let surface = if is_flipped && asked.window == 0 {
        Some(surface_behind(Handle(asked.surface))?)
    } else {
        None
    };
    let window = surface.as_ref().map_or(asked.window, |surface| {
        surface.window.load(Ordering::Relaxed)
    });
    let (to, binding) = if let Some(surface) = surface.filter(|_| window == 0) {
        let binding = surface.binding.lock().clone();
        (surface.destination(), binding)
    } else {
        let bindings = BINDINGS.lock();
        let binding = bindings
            .as_ref()
            .filter(|_| is_flipped)
            .and_then(|bindings| bindings.get(&window))
            .cloned();
        (Destination::Window(window), binding.unwrap_or_default())
    };
    let placement = match to {
        Destination::Window(window) if asked.flags & HAS_AREAS == HAS_AREAS => {
            let place = Place {
                source: asked.source_area,
                target: asked.target_area,
            };
            Placement::in_window(window, place)
        }
        _ => None,
    };
    let shown = Shown {
        _kept: None,
        to,
        has_alpha: !is_flipped,
        history: binding.history,
        interval: match asked.model {
            FLIPS => asked.interval.max(asked.token_interval),
            COPIES => 0,
            _ => asked.interval,
        },
        consumed: if asked.model == COPIES {
            copy_event(asked.token_context)
        } else {
            None
        },
        placement,
        color_space: if is_flipped {
            request
                .cast::<u8>()
                .byte_offset(COLOR_SPACE_AT)
                .cast()
                .read()?
        } else {
            0
        },
        mastering: if is_flipped {
            mastering(request.cast(), asked.token_flags, to)?
        } else {
            None
        },
        changes: if is_flipped {
            changes(request.cast())?
        } else {
            Changes::default()
        },
        frame: latency::present(),
        freed: binding.freed.map(|fence| (fence, asked.number)),
        lead: binding.lead.filter(|_| !asks_for_wait),
    };
    if let Some(shown) = crate::driver::show_known(asked.source, shown) {
        crate::driver::show_presented(shown);
    }
    DONE
}

const _: () = assert!(std::mem::offset_of!(Present, number) == 376);
