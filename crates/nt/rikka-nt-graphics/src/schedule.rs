use std::cell::Cell;
use std::collections::HashMap;
use std::sync::Arc;
use std::sync::atomic::{AtomicU32, Ordering};

use rikka_nt_abi::{Handle, NtStatus};
use rikka_nt_kernel::subsystem::{DONE, Reply, User};
use rikka_sync::RwLock;

use crate::fences::{self, Fence};
use crate::gpu::{Device, halves, is_lost};
use crate::kmt::structures;

pub(crate) trait Engine: Send + Sync {
    fn signal(&self, fence: Arc<Fence>, value: u64);

    fn wait(&self, fence: Arc<Fence>, value: u64);
}

static ENGINES: RwLock<Option<HashMap<u32, Arc<dyn Engine>>>> = RwLock::new(None);

thread_local! {
    static OPENED: Cell<u32> = const { Cell::new(0) };
}

pub(crate) fn opened() -> u32 {
    OPENED.get()
}

pub(crate) fn attach(context: u32, engine: Arc<dyn Engine>) {
    ENGINES
        .write()
        .get_or_insert_default()
        .insert(context, engine);
}

pub(crate) fn detach(context: u32) {
    if let Some(engines) = ENGINES.write().as_mut() {
        engines.remove(&context);
    }
}

fn engine(context: u32) -> Option<Arc<dyn Engine>> {
    ENGINES.read().as_ref()?.get(&context).cloned()
}

const STEP: u32 = 0x40;
static NEXT: AtomicU32 = AtomicU32::new(0x4001_0000);

fn new_name() -> u32 {
    NEXT.fetch_add(STEP, Ordering::Relaxed)
}

structures! {
    CreateDevice {
        adapter: u64,
        flags: u32,
        device: u32,
    }
    CreateContext {
        device: u32,
        node: u32,
        engines: u32,
        flags: u32,
        private: u64,
        private_len: u32,
        client: u32,
        context: u32,
        padding: u32,
    }
    DeviceState {
        device: u32,
        kind: u32,
        state: u32,
    }
    Synchronize {
        context: u32,
        count: u32,
        fences: u64,
        values: u64,
    }
    SynchronizeAll {
        count: u32,
        padding: u32,
        fences: u64,
        flags: u32,
        context_count: u32,
        contexts: u64,
        values: u64,
    }
    CreatePagingQueue {
        device: u32,
        priority: u32,
        queue: u32,
        fence: u32,
        read_at: u64,
        adapter: u32,
        end: u32,
    }
    Calibration {
        adapter: u32,
        node: u32,
        index: u32,
        frequency: [u32; 2],
        ticks: [u32; 2],
        counter: [u32; 2],
        flags: u32,
    }
    QueuedLimit {
        device: u32,
        kind: u32,
        limit: u32,
    }
}

pub(crate) fn create_device(request: User<CreateDevice>) -> Reply {
    if is_lost() {
        return Err(NtStatus::DEVICE_REMOVED);
    }
    let mut asked = request.read()?;
    asked.device = new_name();
    request.write(asked)?;
    DONE
}

pub(crate) fn create_context(request: User<CreateContext>) -> Reply {
    let mut asked = request.read()?;
    asked.context = new_name();
    OPENED.set(asked.context);
    request.write(asked)?;
    DONE
}

pub(crate) fn device_state(request: User<DeviceState>) -> Reply {
    const EXECUTION: u32 = 1;
    const IS_ACTIVE: u32 = 1;
    const IS_HUNG: u32 = 3;
    let mut asked = request.read()?;
    asked.state = match asked.kind {
        EXECUTION if is_lost() => IS_HUNG,
        EXECUTION => IS_ACTIVE,
        _ => 0,
    };
    request.write(asked)?;
    DONE
}

fn signal_on(context: u32, pairs: Vec<(Arc<Fence>, u64)>) -> Reply {
    let engine = engine(context);
    for (fence, value) in pairs {
        tracing::trace!(context, fence = fence.read_at(), value, "signal");
        match &engine {
            Some(engine) => engine.signal(fence, value),
            None => fences::signal(&fence, value)?,
        }
    }
    DONE
}

pub(crate) fn signal(request: User<Synchronize>) -> Reply {
    let asked = request.read()?;
    let pairs = fences::pairs(asked.count, asked.fences, asked.values)?;
    signal_on(asked.context, pairs)
}

pub(crate) fn signal_all(request: User<SynchronizeAll>) -> Reply {
    const ENQUEUES_EVENT: u32 = 1 << 1;
    let asked = request.read()?;
    let contexts = User::<u32>::new(asked.contexts);
    for index in 0..asked.context_count as usize {
        let context = contexts.at(index).read()?;
        let pairs = if asked.flags & ENQUEUES_EVENT != 0 {
            vec![fences::for_event(Handle(asked.values))?]
        } else {
            fences::pairs(asked.count, asked.fences, asked.values)?
        };
        signal_on(context, pairs)?;
    }
    DONE
}

pub(crate) fn wait(request: User<Synchronize>) -> Reply {
    let asked = request.read()?;
    let Some(engine) = engine(asked.context) else {
        return DONE;
    };
    for (fence, value) in fences::pairs(asked.count, asked.fences, asked.values)? {
        tracing::trace!(asked.context, fence = fence.read_at(), value, "wait");
        engine.wait(fence, value);
    }
    DONE
}

pub(crate) fn create_paging_queue(request: User<CreatePagingQueue>) -> Reply {
    let mut asked = request.read()?;
    let (name, fence) = fences::named(0)?;
    asked.queue = new_name();
    asked.fence = name;
    asked.read_at = fence.read_at();
    request.write(asked)?;
    DONE
}

pub(crate) fn calibrate(request: User<Calibration>) -> Reply {
    let mut asked = request.read()?;
    let device = Device::current().ok_or(NtStatus::NOT_FOUND)?;
    let clocks = device.clocks().map_err(|error| {
        tracing::error!("failed to read clocks: {error}");
        NtStatus::UNSUCCESSFUL
    })?;
    let (ticks, counter) = clocks.ok_or(NtStatus::NOT_SUPPORTED)?;
    asked.frequency = halves(device.clock_frequency());
    asked.ticks = halves(ticks);
    asked.counter = halves(counter);
    request.write(asked)?;
    DONE
}

pub(crate) fn limit_queued(request: User<QueuedLimit>) -> Reply {
    const ASKS_FOR_PRESENTS: u32 = 2;
    const USUAL_LIMIT: u32 = 3;
    let mut asked = request.read()?;
    if asked.kind == ASKS_FOR_PRESENTS {
        asked.limit = USUAL_LIMIT;
        request.write(asked)?;
    }
    DONE
}

pub(crate) fn accept(_request: u64) -> Reply {
    DONE
}
