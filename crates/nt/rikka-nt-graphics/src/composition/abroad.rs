use std::collections::HashMap;
use std::sync::OnceLock;

use rikka_nt_shared::Mutex;

use crate::swapchain::{Frame, screen};

#[derive(Debug, Default)]
struct Known {
    extent: [u32; 2],
    home: Option<u64>,
    waiting: Option<Frame>,
}

static KNOWN: OnceLock<Box<Mutex<HashMap<u32, Known>>>> = OnceLock::new();

pub(super) fn prepare() {
    KNOWN.get_or_init(Box::default);
}

pub(super) fn show(surface: u32, frame: Frame, may_wait: bool) -> bool {
    let Some(all) = KNOWN.get() else {
        return false;
    };
    let mut all = all.lock();
    if !may_wait && !all.contains_key(&surface) {
        return false;
    }
    let known = all.entry(surface).or_default();
    let extent = [frame.picture.width, frame.picture.height];
    let has_new_size = std::mem::replace(&mut known.extent, extent) != extent;
    if let Some(window) = known.home {
        drop(all);
        return screen().is_some_and(|screen| {
            let is_shown = screen.show_layer(window, surface, frame);
            if has_new_size {
                screen.place_visuals(window);
            }
            is_shown
        });
    }
    known.waiting = Some(frame);
    true
}

pub(super) fn extent(surface: u32) -> Option<[u32; 2]> {
    let all = KNOWN.get()?.lock();
    all.get(&surface).map(|known| known.extent)
}

pub(super) fn move_in(surface: u32, window: u64) -> Option<Frame> {
    let mut all = KNOWN.get()?.lock();
    let known = all.get_mut(&surface)?;
    known.home = Some(window);
    known.waiting.take()
}

pub(super) fn move_out(surface: u32) {
    if let Some(all) = KNOWN.get()
        && let Some(known) = all.lock().get_mut(&surface)
    {
        known.home = None;
    }
}

pub(super) fn forget(surface: u32) {
    if let Some(all) = KNOWN.get() {
        all.lock().remove(&surface);
    }
}
