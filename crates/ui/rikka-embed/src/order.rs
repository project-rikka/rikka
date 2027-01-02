use std::ops::Range;
use std::os::fd::OwnedFd;

use rikka_compositor_selection::SelectionKind;
use rikka_compositor_surface::BufferHold;
use rikka_compositor_types::OutputScale;
use rikka_picture::Tick;
use rikka_types::{Gesture, Point};

#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Pane {
    pub(crate) width: i32,
    pub(crate) height: i32,
    pub(crate) scale: OutputScale,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum Scroll {
    Notches(Point),
    Glide(Point),
    Rest,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum PointerOrder {
    Moved(Point),
    Travelled(Point),
    Pressed(u32),
    Released(u32),
    Scrolled(Scroll),
    Gestured(Gesture),
    Left,
}

#[derive(Debug)]
pub(crate) enum Order {
    Place(Pane),
    Focused(bool),
    Pointer(PointerOrder),
    Key {
        code: u32,
        pressed: bool,
    },
    Preedit {
        text: String,
        cursor: Option<Range<usize>>,
    },
    Commit(String),
    Tick(Tick),
    Released(BufferHold),
    Offered {
        kind: SelectionKind,
        mime_types: Vec<String>,
    },
    Deliver {
        kind: SelectionKind,
        mime_type: String,
        fd: OwnedFd,
    },
    CloseWindow(u64),
    Stop,
}
