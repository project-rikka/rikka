use std::collections::HashMap;
use std::ops::Range;

use rikka_nt_kernel::subsystem::{Conversion, Width, allocate_static};
use rikka_nt_vulkan_registry::{Command, Objects};
use rikka_sync::Mutex;

const PLACE_WORDS: usize = 2;

/// How far behind a handle of a program the one of the driver lies. In front of
/// it is room for what the loader of Windows dispatches by.
pub(crate) const BEHIND: u8 = size_of::<u64>() as u8;

/// What the loader of Windows wants to find in that room.
const MAGIC: u64 = 0x01cd_c0de;

/// The handles programs have for those calls are dispatched by: all those of
/// 32 bits, and those that come through the loader of Windows.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Handles;

#[derive(Debug, Default)]
struct Places {
    known: HashMap<u64, u64>,
    free: Vec<u64>,
    rooms: Vec<Range<u64>>,
}

static PLACES: Mutex<Option<Places>> = Mutex::new(None);

impl Places {
    fn take(&mut self) -> Option<u64> {
        const WORDS: usize = 8192;
        const PLACE_LEN: u64 = (PLACE_WORDS * size_of::<u64>()) as u64;
        if self.free.is_empty() {
            let start = allocate_static(&[0; WORDS])
                .inspect_err(|status| tracing::error!(%status, "no room for handles of Vulkan"))
                .ok()?;
            let room = start..start + (WORDS * size_of::<u64>()) as u64;
            let count = (WORDS / PLACE_WORDS) as u64;
            let places = (0..count).rev().map(|index| start + index * PLACE_LEN);
            self.free.extend(places);
            self.rooms.push(room);
        }
        self.free.pop()
    }
}

unsafe fn read(place: u64) -> u64 {
    unsafe { ((place + u64::from(BEHIND)) as *const u64).read() }
}

impl Handles {
    /// The handle of the driver, be it behind one of a program or itself.
    pub(crate) fn resolve(self, handle: u64) -> u64 {
        let places = PLACES.lock();
        let mut rooms = places.iter().flat_map(|places| &places.rooms);
        if rooms.any(|room| room.contains(&handle)) {
            unsafe { read(handle) }
        } else {
            handle
        }
    }
}

impl Objects for Handles {
    fn of_driver(&self, program: u64) -> u64 {
        if program == 0 {
            return 0;
        }
        unsafe { read(program) }
    }

    fn of_program(&self, driver: u64) -> u64 {
        if driver == 0 {
            return 0;
        }
        let mut places = PLACES.lock();
        let places = places.get_or_insert_default();
        if let Some(known) = places.known.get(&driver) {
            return *known;
        }
        let Some(place) = places.take() else {
            return 0;
        };
        unsafe { (place as *mut [u64; PLACE_WORDS]).write([MAGIC, driver]) };
        places.known.insert(driver, place);
        place
    }
}

#[derive(Debug)]
pub(crate) struct Converted(pub(crate) &'static Command);

impl Conversion for Converted {
    fn call(&self, arguments: &[u64], function: &dyn Fn(&[u64]) -> u64) -> u64 {
        let width = match Width::of_process() {
            Width::Narrow => rikka_nt_vulkan_registry::Width::Narrow,
            Width::Wide => rikka_nt_vulkan_registry::Width::Wide,
        };
        unsafe { self.0.call(width, arguments, &Handles, function) }
    }
}
