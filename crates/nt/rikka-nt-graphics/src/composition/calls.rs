use std::ops::Range;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, OnceLock};
use std::time::Duration;

use rikka_nt_abi::{Handle, NtStatus};
use rikka_nt_kernel::subsystem::{
    DONE, Deadline, ObjectRef, Protect, Reply, SectionPart, User, allocate, monotonic_nanoseconds,
    new_event, performance_counter, release, wait_with_event,
};
use rikka_nt_motion::area::NOWHERE;
use rikka_sync::Mutex;
use rustc_hash::{FxBuildHasher, FxHashMap};

use super::animation::Moment;
use super::batch::{self, Command};
use super::composer::{self, Moves, until_next_picture};
use super::messenger;
use super::resources::{Node, Resource, SharedNode, kind};
use super::scene::{Scene, add_child};
use super::stage;
use crate::swapchain::{refresh_rate, screen};

#[derive(Debug)]
struct Channel {
    room: Range<usize>,
    waiting: Vec<Command>,
    scene: Scene,
    is_moving: bool,
    batch: u32,
    gone: Vec<u64>,
    completion: Option<ObjectRef>,
    connection: Option<u64>,
}

impl Channel {
    fn node(&self, resource: u32) -> Option<Node> {
        self.scene.node_after(resource, &self.waiting)
    }

    fn show(&mut self, moment: &Moment) {
        let news = self.scene.show(moment);
        self.is_moving = moment.is_moving();
        if let Some(connection) = self.connection {
            for (callback, message) in news {
                messenger::send(connection, callback, message);
            }
        }
    }
}

#[derive(Debug, Default)]
struct Channels {
    all: FxHashMap<u32, Channel>,
    last: u32,
    is_mixed: bool,
}

static CHANNELS: Mutex<Channels> = Mutex::new(Channels {
    all: FxHashMap::with_hasher(FxBuildHasher),
    last: 0,
    is_mixed: false,
});

impl Channels {
    fn get(&mut self, number: u32) -> Result<&mut Channel, NtStatus> {
        self.all.get_mut(&number).ok_or(NtStatus::ACCESS_DENIED)
    }

    fn show(&mut self, now: i64, is_meant: impl Fn(u32, &Channel) -> bool) -> bool {
        let mut is_moving = false;
        for (number, channel) in &mut self.all {
            if is_meant(*number, channel) {
                channel.show(&Moment::at(now));
            }
            is_moving |= channel.is_moving;
        }
        is_moving
    }

    fn show_changed(&mut self, changed: u32) {
        let is_mixed = self.is_mixed;
        let is_moving = self.show(performance_counter(), |number, _| {
            is_mixed || number == changed
        });
        if is_moving {
            composer::animate(moving_channels());
        }
    }
}

#[derive(Debug)]
struct MovingChannels;

fn moving_channels() -> &'static Arc<MovingChannels> {
    static MOVING: OnceLock<Arc<MovingChannels>> = OnceLock::new();
    MOVING.get_or_init(|| Arc::new(MovingChannels))
}

impl Moves for MovingChannels {
    fn step(&self, now: i64) -> bool {
        CHANNELS.lock().show(now, |_, channel| channel.is_moving)
    }
}

pub(crate) fn create_channel(number: User<u32>, len: User<u32>, room: User<u64>) -> Reply {
    let wanted = len.read()? as usize;
    let memory = allocate(wanted.max(1), Protect::READ_WRITE)?;
    let start = memory.start as u64;
    let mut channels = CHANNELS.lock();
    channels.last += 1;
    let given = channels.last;
    let channel = Channel {
        room: memory.clone(),
        waiting: Vec::new(),
        scene: Scene::default(),
        is_moving: false,
        batch: 0,
        gone: Vec::new(),
        completion: None,
        connection: None,
    };
    channels.all.insert(given, channel);
    drop(channels);
    number.write(given)?;
    len.write(memory.len() as u32)?;
    room.write(start)?;
    DONE
}

pub(crate) fn destroy_channel(number: u32) -> Reply {
    let gone = CHANNELS.lock().all.remove(&number);
    let channel = gone.ok_or(NtStatus::ACCESS_DENIED)?;
    release(channel.room.start)?;
    DONE
}

pub(crate) fn create_section(number: u32, resource: u32, len: u64, section: User<Handle>) -> Reply {
    let node = CHANNELS.lock().get(number)?.node(resource);
    let node = node.ok_or(NtStatus::INVALID_PARAMETER)?;
    let (part, handle) = SectionPart::create(len as usize)?;
    node.write().section = Some(part);
    section.write(handle)?;
    DONE
}

pub(crate) fn process_batch(
    number: u32,
    len: u32,
    processed: User<u32>,
    is_waiting: User<u8>,
) -> Reply {
    let room = CHANNELS.lock().get(number)?.room.clone();
    if len as usize > room.len() {
        return Err(NtStatus::INVALID_PARAMETER);
    }
    let commands = batch::read(User::new(room.start as u64), len as usize)?;
    tracing::trace!(?commands, "commands for visuals");
    processed.write(commands.len() as u32)?;
    is_waiting.write(0)?;
    let mut shared = Vec::new();
    {
        let mut channels = CHANNELS.lock();
        let channel = channels.get(number)?;
        for command in commands {
            if let Command::Share { resource, answer } = command {
                shared.push((channel.node(resource), answer));
            } else {
                channel.waiting.push(command);
            }
        }
        channels.is_mixed |= !shared.is_empty();
    }
    for (node, answer) in shared {
        answer.write(open_shared(node.ok_or(NtStatus::ACCESS_DENIED)?))?;
    }
    DONE
}

fn open_shared(node: Node) -> Handle {
    const KIND: &str = "CompositionResource";
    const ALL_ACCESS: u32 = 0x000f_0003;
    ObjectRef::new(KIND, Arc::new(SharedNode(node))).open(ALL_ACCESS)
}

pub(crate) fn create_shared(number: u32, handle: User<Handle>) -> Reply {
    let node = Resource::node(kind::numbered(number));
    CHANNELS.lock().is_mixed = true;
    handle.write(open_shared(node))?;
    DONE
}

pub(crate) fn add_foreign_child(
    number: u32,
    parent: u32,
    child_channel: u32,
    child: u32,
    is_above: u32,
    neighbor_channel: u32,
    neighbor: u32,
) -> Reply {
    let mut channels = CHANNELS.lock();
    let child = channels.get(child_channel)?.node(child);
    let neighbor = channels
        .get(neighbor_channel)
        .ok()
        .and_then(|channel| channel.node(neighbor));
    let parent = channels.get(number)?.node(parent);
    let (Some(parent), Some(child)) = (parent, child) else {
        return Err(NtStatus::INVALID_PARAMETER);
    };
    add_child(&parent, child, is_above != 0, neighbor.as_ref());
    channels.is_mixed = true;
    channels.show_changed(number);
    DONE
}

pub(crate) fn remove_foreign_child(
    number: u32,
    parent: u32,
    child_channel: u32,
    child: u32,
) -> Reply {
    let mut channels = CHANNELS.lock();
    let child = channels.get(child_channel)?.node(child);
    let parent = channels.get(number)?.node(parent);
    let (Some(parent), Some(child)) = (parent, child) else {
        return Err(NtStatus::INVALID_PARAMETER);
    };
    parent
        .write()
        .children
        .retain(|known| !Arc::ptr_eq(known, &child));
    channels.show_changed(number);
    DONE
}

#[allow(clippy::too_many_arguments)]
pub(crate) fn commit_channel(
    number: u32,
    batch: User<u32>,
    is_done: User<u8>,
    _is_last: u32,
    _synchronization: u64,
    _data: u64,
    _resources: u64,
    _resource_count: u32,
) -> Reply {
    let (count, completion) = {
        let mut channels = CHANNELS.lock();
        let channel = channels.get(number)?;
        let commands = std::mem::take(&mut channel.waiting);
        let gone = channel.scene.change(commands, performance_counter());
        channel.gone.extend(gone);
        channel.batch += 1;
        let told = (channel.batch, channel.completion.clone());
        channels.show_changed(number);
        told
    };
    if let Some(batch) = batch.given() {
        batch.write(count)?;
    }
    if let Some(is_done) = is_done.given() {
        is_done.write(1)?;
    }
    if let Some(event) = &completion {
        event.set_event()?;
    }
    DONE
}

pub(crate) fn batch_identifier(number: u32, _which: u32, to: User<u32>) -> Reply {
    let batch = CHANNELS.lock().get(number)?.batch;
    to.write(batch)?;
    DONE
}

pub(crate) fn set_completion_event(number: u32, event: Handle, _is_once: u32) -> Reply {
    let event = if event.is_null() {
        None
    } else {
        Some(ObjectRef::from_handle(event)?)
    };
    CHANNELS.lock().get(number)?.completion = event;
    DONE
}

pub(crate) fn set_connection(number: u32, is_other: bool, connection: u64) -> Reply {
    if !is_other {
        CHANNELS.lock().get(number)?.connection = Some(connection).filter(|given| *given != 0);
    }
    if connection != 0 {
        messenger::admit(connection);
    }
    DONE
}

pub(crate) fn wait_for_channel(number: u32, _patience: u32) -> Reply {
    CHANNELS.lock().get(number)?;
    DONE
}

pub(crate) fn wait_for_clock(count: u32, handles: User<Handle>, patience: u32) -> Reply {
    const FOR_EVER: u32 = u32::MAX;
    const MOST_OBJECTS: u32 = 31;
    if count > MOST_OBJECTS {
        return Err(NtStatus::INVALID_PARAMETER);
    }
    let objects = handles
        .read_all(count as usize)?
        .into_iter()
        .map(ObjectRef::from_handle)
        .collect::<Result<Vec<_>, _>>()?;
    let picture = until_next_picture();
    let patience = match patience {
        FOR_EVER => Duration::MAX,
        patience => Duration::from_millis(patience.into()),
    };
    let nothing = new_event(true);
    let pause = picture.min(patience).as_nanos() as u64;
    let deadline = Deadline::Monotonic(monotonic_nanoseconds() + pause);
    Ok(match wait_with_event(&objects, &nothing, deadline)? {
        Some(index) => NtStatus(index as u32),
        None if picture <= patience => NtStatus(count),
        None => NtStatus::TIMEOUT,
    })
}

pub(crate) fn synchronize(number: u32, _information: u64) -> Reply {
    CHANNELS.lock().get(number)?;
    DONE
}

pub(crate) fn deleted_resources(
    number: u32,
    capacity: u32,
    tags: User<u64>,
    count: User<u32>,
) -> Reply {
    let told: Vec<u64> = {
        let mut channels = CHANNELS.lock();
        let gone = &mut channels.get(number)?.gone;
        gone.drain(..gone.len().min(capacity as usize)).collect()
    };
    tags.write_all(&told)?;
    count.write(told.len() as u32)?;
    DONE
}

pub(crate) fn release_all(number: u32, _information: u64) -> Reply {
    CHANNELS.lock().get(number)?.scene.clear();
    DONE
}

#[derive(Debug)]
pub(super) struct Target {
    pub(super) window: u64,
    pub(super) height: Height,
    pub(super) is_gone: AtomicBool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Height {
    Frame,
    Back,
    Front,
}

impl Height {
    fn of(kind: u32) -> Self {
        match kind {
            0 => Self::Back,
            1 => Self::Front,
            _ => Self::Frame,
        }
    }
}

static TARGETS: Mutex<Vec<Arc<Target>>> = Mutex::new(Vec::new());

pub(crate) fn create_target(window: u64, kind: u32, handle: User<Handle>) -> bool {
    const KIND: &str = "Composition";
    const ALL_ACCESS: u32 = 0x000f_0003;
    let target = Arc::new(Target {
        window,
        height: Height::of(kind),
        is_gone: AtomicBool::new(false),
    });
    TARGETS.lock().push(target.clone());
    let object = ObjectRef::new(KIND, target);
    handle.write(object.open(ALL_ACCESS)).is_ok()
}

#[derive(Debug)]
pub(super) struct WindowPicture {
    pub(super) window: u64,
}

pub(crate) fn open_window_picture(window: u64, handle: User<Handle>) -> bool {
    const KIND: &str = "Composition";
    const ALL_ACCESS: u32 = 0x000f_0003;
    if screen().and_then(|screen| screen.size(window)).is_none() {
        return false;
    }
    let object = ObjectRef::new(KIND, Arc::new(WindowPicture { window }));
    handle.write(object.open(ALL_ACCESS)).is_ok()
}

/// Used by the window manager when the client area of a window changed or
/// became visible.
pub fn window_changed(window: u64) {
    stage::window_changed(window);
    let mut channels = CHANNELS.lock();
    let outgrown: Vec<u32> = channels
        .all
        .iter()
        .filter(|(_, channel)| channel.scene.is_outgrown_by(window))
        .map(|(number, _)| *number)
        .collect();
    if outgrown.is_empty() {
        return;
    }
    for number in outgrown {
        if let Ok(channel) = channels.get(number) {
            channel.is_moving = true;
        }
    }
    drop(channels);
    composer::animate(moving_channels());
}

/// The window that takes what the mouse does at a point of the client area of
/// a window, when visuals of this process show there that ask for it.
pub fn taker_of_input(window: u64, point: [f32; 2]) -> Option<u64> {
    let moment = Moment::at(performance_counter());
    let channels = CHANNELS.lock();
    let mut scenes = channels.all.values().map(|channel| &channel.scene);
    scenes.find_map(|scene| scene.taker_of_input(window, point, &moment))
}

pub(crate) fn destroy_target(window: u64, kind: u32) -> bool {
    let height = Height::of(kind);
    let gone: Vec<_> = TARGETS
        .lock()
        .extract_if(.., |target| {
            target.window == window && target.height == height
        })
        .collect();
    for target in &gone {
        target.is_gone.store(true, Ordering::Release);
        stage::set(window, height, Vec::new(), NOWHERE, Vec::new());
    }
    !gone.is_empty()
}

#[derive(Clone, Copy, Debug)]
#[repr(C)]
pub(crate) struct FrameStatistics {
    last: i64,
    rate: [u32; 2],
    now: i64,
    frequency: i64,
    next: i64,
}

unsafe impl rikka_nt_abi::Plain for FrameStatistics {}

pub(crate) fn frame_statistics(to: User<FrameStatistics>, _more: u64) -> Reply {
    const FREQUENCY: i64 = 10_000_000;
    const THOUSANDTHS: u32 = 1000;
    let refresh = refresh_rate();
    let now = performance_counter();
    let frame = FREQUENCY * i64::from(THOUSANDTHS) / i64::from(refresh);
    let last = now - now % frame;
    to.write(FrameStatistics {
        last,
        rate: [refresh, THOUSANDTHS],
        now,
        frequency: FREQUENCY,
        next: last + frame,
    })?;
    DONE
}

pub(crate) fn accept_choice(_choice: u32) -> Reply {
    DONE
}

pub(crate) fn accept_application(_flags: u32, _len: u64, _name: u64) -> Reply {
    DONE
}
