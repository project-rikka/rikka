use std::cell::{Cell, RefCell};

use rikka_nt_motion::area::{NOWHERE, around};

use crate::swapchain::ShownWindow;

const MOST_DEPTH: u32 = 64;

#[derive(Debug)]
pub(in crate::composition) struct Moment {
    now: i64,
    is_moving: Cell<bool>,
    below: Cell<[f32; 4]>,
    windows: RefCell<Vec<ShownWindow>>,
    depth: Cell<u32>,
}

impl Moment {
    pub(in crate::composition) fn at(now: i64) -> Self {
        Self {
            now,
            is_moving: Cell::new(false),
            below: Cell::new(NOWHERE),
            windows: RefCell::default(),
            depth: Cell::new(0),
        }
    }

    pub(in crate::composition) fn now(&self) -> i64 {
        self.now
    }

    pub(in crate::composition) fn is_moving(&self) -> bool {
        self.is_moving.get()
    }

    pub(in crate::composition) fn goes_on(&self) {
        self.is_moving.set(true);
    }

    pub(in crate::composition) fn show_below(&self, area: [f32; 4]) {
        self.below.set(around(self.below.get(), area));
    }

    pub(in crate::composition) fn take_below(&self) -> [f32; 4] {
        self.below.replace(NOWHERE)
    }

    pub(in crate::composition) fn show_window(&self, window: ShownWindow) {
        self.windows.borrow_mut().push(window);
    }

    pub(in crate::composition) fn take_windows(&self) -> Vec<ShownWindow> {
        self.windows.take()
    }

    pub(in crate::composition) fn enter<T>(&self, act: impl FnOnce() -> T) -> Option<T> {
        self.deeper(|| Some(act()))
    }

    pub(in crate::composition) fn deeper<T>(&self, ask: impl FnOnce() -> Option<T>) -> Option<T> {
        let depth = self.depth.get();
        if depth >= MOST_DEPTH {
            return None;
        }
        self.depth.set(depth + 1);
        let answer = ask();
        self.depth.set(depth);
        answer
    }
}
