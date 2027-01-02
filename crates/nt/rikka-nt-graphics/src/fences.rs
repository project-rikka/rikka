mod common;
mod watcher;

use std::collections::HashMap;
use std::sync::atomic::{AtomicU32, AtomicU64, Ordering};
use std::sync::{Arc, Weak};

use rikka_nt_abi::{Handle, NtStatus, ObjectAttributes};
use rikka_nt_kernel::subsystem::{DONE, ObjectRef, Reply, User};
use rikka_sync::{Condvar, Mutex, RwLock};
use rikka_vulkan::vk;
use rikka_vulkan_memory::Placement;

use crate::allocation;
use crate::gpu::{Buffer, Device, Error, is_lost, noting_loss};
use crate::kmt::structures;
use crate::shared::Shared;

use common::Reach;
pub use common::{Progress, SharedFence};
use watcher::Watcher;

structures! {
    CreateFence {
        device: u32,
        padding: u32,
        kind: u32,
        flags: u32,
        initial: u64,
        read_at: u64,
        address: u64,
        affinity: u32,
        more_padding: u32,
        reserved: [u64; 4],
        shared: u32,
        end: u32,
        fence: u32,
        last: u32,
    }
    OpenShared {
        handle: Handle,
        device: u32,
        flags: u32,
        fence: u32,
        padding: u32,
        read_at: u64,
        address: u64,
    }
    SignalFromProgram {
        device: u32,
        count: u32,
        fences: u64,
        values: u64,
        flags: u32,
        end: u32,
    }
    WaitFromProgram {
        device: u32,
        count: u32,
        fences: u64,
        values: u64,
        event: u64,
        flags: u32,
        end: u32,
    }
}

const WORDS_IN_PAGE: usize = 8192;
const WORD_LEN: usize = size_of::<u64>();
const WORD_USAGE: vk::BufferUsageFlags2 = vk::BufferUsageFlags2::TRANSFER_DST;

struct Page {
    buffer: Buffer,
    free: Vec<u32>,
}

#[derive(Debug)]
enum Home {
    Page(usize, u32),
    Shared(Option<Buffer>),
}

#[derive(Debug)]
pub(crate) struct Fence {
    own: Weak<Self>,
    device: &'static Device,
    semaphore: Mutex<vk::Semaphore>,
    read_at: u64,
    address: u64,
    home: Home,
    reach: Reach,
    retired: Mutex<Vec<vk::Semaphore>>,
    watcher: Mutex<Option<Watcher>>,
    waits: Mutex<Vec<Arc<Wait>>>,
}

static PAGES: Mutex<Vec<Page>> = Mutex::new(Vec::new());
static BY_ADDRESS: RwLock<Option<HashMap<u64, Arc<Fence>>>> = RwLock::new(None);
static BY_NAME: RwLock<Option<HashMap<u32, Arc<Fence>>>> = RwLock::new(None);
static COMMON: Mutex<Option<HashMap<usize, Weak<Fence>>>> = Mutex::new(None);
static LIVE: Mutex<Option<HashMap<u64, Weak<Fence>>>> = Mutex::new(None);

fn take_word(device: &Device) -> Result<(usize, u32, u64, u64), Error> {
    let mut pages = PAGES.lock();
    let index = match pages.iter().position(|page| !page.free.is_empty()) {
        Some(index) => index,
        None => {
            let len = (WORDS_IN_PAGE * WORD_LEN) as u64;
            pages.push(Page {
                buffer: Buffer::new(device, len, WORD_USAGE, Placement::Readback)?,
                free: (0..WORDS_IN_PAGE as u32).rev().collect(),
            });
            pages.len() - 1
        }
    };
    let page = &mut pages[index];
    let word = page.free.pop().ok_or(Error::NoGpu)?;
    let mapped = page.buffer.mapped.ok_or(Error::NoGpu)?;
    Ok((index, word, mapped, page.buffer.address))
}

impl Fence {
    fn new(device: &'static Device, initial: u64) -> Result<Arc<Self>, Error> {
        let (page, word, mapped, address) = take_word(device)?;
        let offset = u64::from(word) * WORD_LEN as u64;
        let semaphore = device.timeline_from(initial)?;
        let fence = Arc::new_cyclic(|own| Self {
            own: own.clone(),
            device,
            semaphore: Mutex::new(semaphore),
            read_at: mapped + offset,
            address: address + offset,
            home: Home::Page(page, word),
            reach: Reach::Own(Arc::new(Progress::new(initial))),
            retired: Mutex::default(),
            watcher: Mutex::default(),
            waits: Mutex::default(),
        });
        fence.register();
        fence.write(initial);
        Ok(fence)
    }

    fn register(self: &Arc<Self>) {
        let mut live = LIVE.lock();
        let live = live.get_or_insert_default();
        live.insert(self.read_at, Arc::downgrade(self));
    }

    fn lose(&self) {
        self.write(u64::MAX);
        self.reach.with(|progress| progress.raise(u64::MAX));
        self.settle();
    }

    fn exported(device: &'static Device, initial: u64) -> Result<Arc<Self>, Error> {
        let (semaphore, timeline) = device.exported_timeline(initial)?;
        let (word, backing) = Buffer::exported(device, WORD_LEN as u64, WORD_USAGE, true)?;
        let shared = Shared::new(|| SharedFence {
            timeline,
            word: backing,
            progress: Progress::new(initial),
        });
        let fence = Self::common(device, &shared, semaphore, word)?;
        fence.write(initial);
        Ok(fence)
    }

    pub(crate) fn of(shared: &Shared<SharedFence>) -> Result<Arc<Self>, Error> {
        let known = |common: &HashMap<usize, Weak<Self>>| common.get(&shared.identity())?.upgrade();
        if let Some(fence) = COMMON.lock().as_ref().and_then(known) {
            return Ok(fence);
        }
        let device = Device::current().ok_or(Error::NoGpu)?;
        let semaphore = device.imported_timeline(&shared.timeline)?;
        let word = Buffer::imported(device, WORD_LEN as u64, WORD_USAGE, &shared.word)?;
        Self::common(device, shared, semaphore, word)
    }

    fn common(
        device: &'static Device,
        shared: &Shared<SharedFence>,
        semaphore: vk::Semaphore,
        word: Buffer,
    ) -> Result<Arc<Self>, Error> {
        let read_at = word.mapped.ok_or(Error::NoGpu)?;
        let fence = Arc::new_cyclic(|own| Self {
            own: own.clone(),
            device,
            semaphore: Mutex::new(semaphore),
            read_at,
            address: word.address,
            home: Home::Shared(Some(word)),
            reach: Reach::Shared(Arc::new(shared.hold())),
            retired: Mutex::default(),
            watcher: Mutex::default(),
            waits: Mutex::default(),
        });
        fence.register();
        if is_lost() {
            fence.write(u64::MAX);
        }
        let mut common = COMMON.lock();
        let common = common.get_or_insert_default();
        common.retain(|_, fence| fence.strong_count() != 0);
        common.insert(shared.identity(), Arc::downgrade(&fence));
        Ok(fence)
    }

    fn shared(&self) -> Option<Shared<SharedFence>> {
        match &self.reach {
            Reach::Shared(held) => held.get(),
            Reach::Own(_) => None,
        }
    }

    pub(crate) fn watch(&self, value: u64) {
        if self.is_reached(value) {
            self.settle();
            return;
        }
        let mut watcher = self.watcher.lock();
        let watcher = watcher.get_or_insert_with(|| {
            let (reach, own) = (self.reach.clone(), self.own.clone());
            Watcher::start(self.device, self.semaphore(), reach, own)
                .expect("threads can be started")
        });
        watcher.add(value);
    }

    fn word(&self) -> &AtomicU64 {
        unsafe { &*(self.read_at as *const AtomicU64) }
    }

    fn write(&self, value: u64) {
        let value = if is_lost() { u64::MAX } else { value };
        self.word().store(value, Ordering::Release);
    }

    pub(crate) fn read_at(&self) -> u64 {
        self.read_at
    }

    pub(crate) fn semaphore(&self) -> vk::Semaphore {
        *self.semaphore.lock()
    }

    pub(crate) fn record(&self, device: &Device, commands: vk::CommandBuffer, value: u64) {
        let seen = vk::MemoryBarrier2::default()
            .src_stage_mask(vk::PipelineStageFlags2::ALL_TRANSFER)
            .src_access_mask(vk::AccessFlags2::TRANSFER_WRITE)
            .dst_stage_mask(vk::PipelineStageFlags2::HOST)
            .dst_access_mask(vk::AccessFlags2::HOST_READ);
        device.update(commands, self.address, &value.to_le_bytes());
        device.put_barrier(commands, seen);
    }

    pub(crate) fn prepare(&self, value: u64) -> Result<bool, Error> {
        if matches!(self.reach, Reach::Shared(_)) {
            let semaphore = self.semaphore();
            let reached = unsafe { self.device.raw.get_semaphore_counter_value(semaphore) };
            return Ok(value > noting_loss(reached)?);
        }
        let handed_over = self.reach.with(Progress::value);
        if value > handed_over {
            return Ok(true);
        }
        if value < handed_over {
            let fresh = self.device.timeline_from(value)?;
            let old = std::mem::replace(&mut *self.semaphore.lock(), fresh);
            if self.watcher.lock().take().is_none() {
                self.retired.lock().push(old);
            }
            self.reach.with(|progress| progress.set(value));
        }
        Ok(false)
    }

    pub(crate) fn handed_over(&self, value: u64) {
        self.reach.with(|progress| progress.raise(value));
    }

    pub(crate) fn is_handed_over(&self, value: u64) -> bool {
        self.reach.with(|progress| progress.value() >= value)
    }

    pub(crate) fn wait_until_handed_over(&self, value: u64) {
        self.reach
            .with(|progress| progress.wait_until(|handed_over| handed_over >= value));
    }

    fn signal(&self, value: u64) -> Result<(), Error> {
        if is_lost() {
            return Ok(());
        }
        let grows = self.prepare(value)?;
        self.write(value);
        if grows {
            let information = vk::SemaphoreSignalInfo::default()
                .semaphore(self.semaphore())
                .value(value);
            noting_loss(unsafe { self.device.raw.signal_semaphore(&information) })?;
        }
        self.handed_over(value);
        self.settle();
        Ok(())
    }

    fn is_reached(&self, value: u64) -> bool {
        self.word().load(Ordering::Acquire) >= value
    }

    pub(crate) fn settle(&self) {
        let waits = std::mem::take(&mut *self.waits.lock());
        let mut left = Vec::new();
        for wait in waits {
            match wait.settle() {
                Ok(true) => {}
                Ok(false) => left.push(wait),
                Err(status) => tracing::warn!(%status, "failed to act on fence"),
            }
        }
        if left.is_empty() {
            return;
        }
        let checked = left.clone();
        self.waits.lock().append(&mut left);
        for wait in checked {
            if let Err(status) = wait.settle() {
                tracing::warn!(%status, "failed to act on fence");
            }
        }
    }
}

impl Drop for Fence {
    fn drop(&mut self) {
        if let Some(live) = LIVE.lock().as_mut() {
            live.remove(&self.read_at);
        }
        let mut left = std::mem::take(self.retired.get_mut());
        if self.watcher.get_mut().take().is_none() {
            left.push(*self.semaphore.get_mut());
        }
        for semaphore in left {
            unsafe { self.device.raw.destroy_semaphore(semaphore) };
        }
        match &mut self.home {
            Home::Page(page, word) => {
                if let Some(page) = PAGES.lock().get_mut(*page) {
                    page.free.push(*word);
                }
            }
            Home::Shared(word) => {
                if let Some(word) = word.take() {
                    word.destroy(self.device);
                }
            }
        }
    }
}

pub(crate) fn lose_all() {
    let live: Vec<_> = LIVE
        .lock()
        .iter()
        .flat_map(|live| live.values())
        .filter_map(Weak::upgrade)
        .collect();
    for fence in live {
        fence.lose();
    }
}

pub(crate) fn at_address(address: u64) -> Option<Arc<Fence>> {
    BY_ADDRESS.read().as_ref()?.get(&address).cloned()
}

pub(crate) fn by_name(name: u32) -> Option<Arc<Fence>> {
    BY_NAME.read().as_ref()?.get(&name).cloned()
}

fn failed(error: Error) -> NtStatus {
    tracing::error!("fence failed: {error}");
    NtStatus::UNSUCCESSFUL
}

pub(crate) fn create(request: User<CreateFence>) -> Reply {
    const MONITORED: u32 = 5;
    const IS_SHARED: u32 = 1 << 0;
    const WITH_HANDLES: u32 = 1 << 1;
    let mut asked = request.read()?;
    if asked.kind == MONITORED {
        let device = Device::current().ok_or(NtStatus::NOT_FOUND)?;
        let made = if asked.flags & IS_SHARED == 0 {
            Fence::new(device, asked.initial)
        } else {
            Fence::exported(device, asked.initial)
        };
        let fence = made.map_err(failed)?;
        if asked.flags & WITH_HANDLES == 0 {
            asked.shared = fence.shared().map_or(0, |shared| shared.number());
        }
        asked.read_at = fence.read_at;
        asked.address = fence.address;
        asked.fence = introduce(fence);
    } else {
        asked.fence = new_name();
        asked.shared = asked.fence;
    }
    request.write(asked)?;
    DONE
}

fn new_name() -> u32 {
    const STEP: u32 = 0x40;
    static NEXT: AtomicU32 = AtomicU32::new(0x6001_0000);
    NEXT.fetch_add(STEP, Ordering::Relaxed)
}

fn introduce(fence: Arc<Fence>) -> u32 {
    let name = new_name();
    BY_ADDRESS
        .write()
        .get_or_insert_default()
        .insert(fence.address, fence.clone());
    BY_NAME.write().get_or_insert_default().insert(name, fence);
    name
}

pub(crate) fn named(initial: u64) -> Result<(u32, Arc<Fence>), NtStatus> {
    let device = Device::current().ok_or(NtStatus::NOT_FOUND)?;
    let fence = Fence::new(device, initial).map_err(failed)?;
    Ok((introduce(fence.clone()), fence))
}

pub(crate) fn for_event(event: Handle) -> Result<(Arc<Fence>, u64), NtStatus> {
    const DUE: u64 = 1;
    let device = Device::current().ok_or(NtStatus::NOT_FOUND)?;
    let fence = Fence::new(device, 0).map_err(failed)?;
    let action = Action::Set(ObjectRef::from_handle(event)?);
    Wait::start(vec![(fence.clone(), DUE)], true, action)?;
    Ok((fence, DUE))
}

pub(crate) fn open(request: User<[u32; 2]>) -> Reply {
    let [number, _] = request.read()?;
    let name = match Shared::from_number(number) {
        Some(shared) => introduce(Fence::of(&shared).map_err(failed)?),
        None => new_name(),
    };
    request.write([number, name])?;
    DONE
}

struct Nameless;

pub(crate) fn share(
    count: u32,
    names: User<u32>,
    attributes: User<ObjectAttributes>,
    access: u32,
    handle: User<Handle>,
) -> Reply {
    let names = names.read_all(count as usize)?;
    if allocation::share(&names, attributes, access, handle)? {
        return DONE;
    }
    let fences: Vec<_> = names.into_iter().filter_map(by_name).collect();
    if fences.is_empty() {
        const KIND: &str = "DxgkSharedSyncObject";
        let nameless = ObjectRef::new(KIND, Arc::new(Nameless));
        handle.write(nameless.open(access))?;
        return DONE;
    }
    let shared = fences.iter().find_map(|fence| fence.shared());
    let shared = shared.ok_or(NtStatus::INVALID_PARAMETER)?;
    handle.write(shared.open_as(attributes, access)?)?;
    DONE
}

pub(crate) fn shared(object: &ObjectRef) -> Option<Arc<Fence>> {
    Fence::of(&Shared::from_object(object)?)
        .inspect_err(|error| tracing::warn!("failed to open fence: {error}"))
        .ok()
}

pub(crate) fn open_shared(request: User<OpenShared>) -> Reply {
    let mut asked = request.read()?;
    let fence = shared(&ObjectRef::from_handle(asked.handle)?).ok_or(NtStatus::INVALID_HANDLE)?;
    asked.read_at = fence.read_at;
    asked.address = fence.address;
    asked.fence = introduce(fence);
    request.write(asked)?;
    DONE
}

pub(crate) fn release_at(
    fence: Arc<Fence>,
    value: u64,
    semaphore: ObjectRef,
) -> Result<(), NtStatus> {
    Wait::start(vec![(fence, value)], true, Action::Release(semaphore))
}

pub(crate) fn signal(fence: &Fence, value: u64) -> Result<(), NtStatus> {
    fence.signal(value).map_err(failed)
}

pub(crate) fn destroy(request: User<u32>) -> Reply {
    let name = request.read()?;
    let mut names = BY_NAME.write();
    let Some(names) = names.as_mut() else {
        return DONE;
    };
    if let Some(fence) = names.remove(&name)
        && !names.values().any(|known| Arc::ptr_eq(known, &fence))
        && let Some(known) = BY_ADDRESS.write().as_mut()
    {
        known.remove(&fence.address);
    }
    DONE
}

pub(crate) fn pairs(
    count: u32,
    names: u64,
    values: u64,
) -> Result<Vec<(Arc<Fence>, u64)>, NtStatus> {
    let (names, values) = (User::<u32>::new(names), User::<u64>::new(values));
    let mut pairs = Vec::new();
    for index in 0..count as usize {
        if let Some(fence) = by_name(names.at(index).read()?) {
            pairs.push((fence, values.at(index).read()?));
        }
    }
    Ok(pairs)
}

pub(crate) fn signal_from_program(request: User<SignalFromProgram>) -> Reply {
    let asked = request.read()?;
    for (fence, value) in pairs(asked.count, asked.fences, asked.values)? {
        signal(&fence, value)?;
    }
    DONE
}

pub(crate) fn let_go_on(lead: &ObjectRef) -> Result<(), NtStatus> {
    match lead.release_semaphore() {
        Err(NtStatus::SEMAPHORE_LIMIT_EXCEEDED) => Ok(()),
        released => released,
    }
}

#[derive(Debug)]
enum Action {
    Set(ObjectRef),
    Release(ObjectRef),
    Wake(Arc<(Mutex<bool>, Condvar)>),
}

impl Action {
    fn run(self) -> Result<(), NtStatus> {
        match self {
            Self::Set(event) => event.set_event(),
            Self::Release(semaphore) => let_go_on(&semaphore),
            Self::Wake(done) => {
                *done.0.lock() = true;
                done.1.notify_one();
                Ok(())
            }
        }
    }
}

#[derive(Debug)]
struct Wait {
    fences: Vec<(Arc<Fence>, u64)>,
    needs_all: bool,
    action: Mutex<Option<Action>>,
}

impl Wait {
    fn start(
        fences: Vec<(Arc<Fence>, u64)>,
        needs_all: bool,
        action: Action,
    ) -> Result<(), NtStatus> {
        let wait = Arc::new(Self {
            fences,
            needs_all,
            action: Mutex::new(Some(action)),
        });
        for (fence, _) in &wait.fences {
            fence.waits.lock().push(wait.clone());
        }
        if wait.settle()? {
            return Ok(());
        }
        for (fence, value) in &wait.fences {
            if matches!(fence.reach, Reach::Shared(_)) {
                fence.watch(*value);
            }
        }
        Ok(())
    }

    fn is_over(&self) -> bool {
        let mut reached = self
            .fences
            .iter()
            .map(|(fence, value)| fence.is_reached(*value));
        if self.needs_all {
            reached.all(|reached| reached)
        } else {
            reached.any(|reached| reached)
        }
    }

    fn settle(&self) -> Result<bool, NtStatus> {
        if !self.is_over() {
            return Ok(false);
        }
        if let Some(action) = self.action.lock().take() {
            action.run()?;
        }
        Ok(true)
    }
}

pub(crate) fn wait_from_program(request: User<WaitFromProgram>) -> Reply {
    const ANY: u32 = 1;
    let asked = request.read()?;
    let fences = pairs(asked.count, asked.fences, asked.values)?;
    if fences.is_empty() {
        return DONE;
    }
    let needs_all = asked.flags & ANY == 0;
    if asked.event != 0 {
        let event = ObjectRef::from_handle(Handle(asked.event))?;
        Wait::start(fences, needs_all, Action::Set(event))?;
        return DONE;
    }
    let done = Arc::new((Mutex::new(false), Condvar::new()));
    Wait::start(fences, needs_all, Action::Wake(done.clone()))?;
    let (is_done, changed) = &*done;
    drop(changed.wait_while(is_done.lock(), |is_done| !*is_done));
    DONE
}

const _: () = assert!(size_of::<CreateFence>() == 96);
