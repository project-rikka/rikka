use std::os::fd::OwnedFd;

use crate::packet::{wire_enum, wire_flags, wire_messages, wire_struct};

pub const DISPLAY_VARIABLE: &str = "RIKKA_GECKO_DISPLAY";

pub const RENDER_NODE_VARIABLE: &str = "RIKKA_GECKO_RENDER_NODE";

pub const DRAG_MARKER: &str = "application/x-rikka-gecko-drag";

pub type ViewId = u32;

wire_flags! {
    #[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash)]
    pub struct Modifiers: u8 {
        const SHIFT = 1;
        const CONTROL = 2;
        const ALT = 4;
        const LOGO = 8;
    }
}

wire_flags! {
    #[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash)]
    pub struct DragActions: u8 {
        const COPY = 1;
        const MOVE = 2;
        const LINK = 4;
    }
}

wire_flags! {
    #[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash)]
    pub struct Hints: u32 {
        const SPELLCHECK = 1;
        const AUTO_CAPITALIZATION = 2;
        const SENSITIVE = 4;
        const MULTILINE = 8;
    }
}

wire_enum! {
    #[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
    pub enum Button {
        Primary = 0,
        Middle = 1,
        Secondary = 2,
    }
}

wire_enum! {
    #[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
    pub enum ScrollSource {
        Wheel = 0,
        Continuous = 1,
    }
}

wire_enum! {
    #[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
    pub enum Phase {
        Began = 0,
        Moved = 1,
        Ended = 2,
        Cancelled = 3,
    }
}

wire_enum! {
    #[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
    pub enum SelectionKind {
        Clipboard = 0,
        Primary = 1,
    }
}

wire_enum! {
    #[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
    pub enum DragAction {
        Declined = 0,
        Copy = 1,
        Move = 2,
        Link = 3,
    }
}

wire_enum! {
    #[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
    pub enum Purpose {
        Normal = 0,
        Digits = 1,
        Number = 2,
        Phone = 3,
        Url = 4,
        Email = 5,
        Password = 6,
        Date = 7,
        Time = 8,
        Datetime = 9,
    }
}

wire_struct! {
    #[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
    pub struct TextInput {
        pub purpose: Purpose,
        pub hints: Hints,
    }
}

wire_struct! {
    #[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
    pub struct DeviceRect {
        pub x: i32,
        pub y: i32,
        pub width: i32,
        pub height: i32,
    }
}

wire_struct! {
    #[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
    pub struct Span {
        pub start: u32,
        pub end: u32,
    }
}

wire_struct! {
    #[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
    pub struct Image {
        pub width: u32,
        pub height: u32,
        pub hotspot_x: i32,
        pub hotspot_y: i32,
    }
}

wire_struct! {
    #[derive(Debug)]
    pub struct DragIcon {
        pub image: Image,
        pub pixels: OwnedFd,
    }
}

wire_messages! {
    #[derive(Debug)]
    pub enum EmbedderMessage {
        Geometry = 1 { view: ViewId, width: u32, height: u32, scale: f64 },
        Visibility = 2 { view: ViewId, visible: bool },
        Focus = 3 { view: ViewId, focused: bool },
        Fullscreen = 4 { view: ViewId, fullscreen: bool },
        Frame = 5 { view: ViewId, time: u64, period: u64 },
        PointerMotion = 6 { view: ViewId, x: f32, y: f32, modifiers: Modifiers },
        PointerLeave = 7 { view: ViewId },
        PointerButton = 8 {
            view: ViewId,
            x: f32,
            y: f32,
            button: Button,
            pressed: bool,
            modifiers: Modifiers,
        },
        PointerRelative = 9 { view: ViewId, dx: f32, dy: f32 },
        Scroll = 10 {
            view: ViewId,
            x: f32,
            y: f32,
            dx: f32,
            dy: f32,
            source: ScrollSource,
            modifiers: Modifiers,
        },
        Pinch = 11 {
            view: ViewId,
            x: f32,
            y: f32,
            phase: Phase,
            scale: f32,
            modifiers: Modifiers,
        },
        Hold = 12 { view: ViewId, phase: Phase },
        Key = 13 {
            view: ViewId,
            pressed: bool,
            code: u32,
            key: String,
            modifiers: Modifiers,
        },
        Preedit = 14 { view: ViewId, text: String, cursor: Option<Span> },
        Commit = 15 { view: ViewId, text: String },
        Selection = 16 { kind: SelectionKind, mimes: Vec<String> },
        SelectionSend = 17 { kind: SelectionKind, serial: u32, mime: String, fd: OwnedFd },
        DragEnter = 18 {
            view: ViewId,
            serial: u32,
            x: f32,
            y: f32,
            mimes: Vec<String>,
            actions: DragActions,
            own: bool,
        },
        DragMotion = 19 { view: ViewId, x: f32, y: f32 },
        DragLeave = 20 { view: ViewId },
        DragDrop = 21 { view: ViewId, x: f32, y: f32 },
        DragSend = 22 { serial: u32, mime: String, fd: OwnedFd },
        DragEnded = 23 { serial: u32, action: DragAction },
    }
}

wire_messages! {
    #[derive(Debug)]
    pub enum GeckoMessage {
        ViewCreated = 1 { view: ViewId },
        ViewDestroyed = 2 { view: ViewId },
        Surface = 3 { view: ViewId, socket: OwnedFd },
        WantFrames = 4 { view: ViewId, wanted: bool },
        Cursor = 5 { view: ViewId, name: String },
        CursorImage = 6 { view: ViewId, image: Image, pixels: OwnedFd },
        TextInputState = 7 { view: ViewId, input: Option<TextInput> },
        Caret = 8 { view: ViewId, rect: DeviceRect },
        FullscreenRequest = 9 { view: ViewId, fullscreen: bool },
        FocusRequest = 10 { view: ViewId },
        PointerLock = 11 { view: ViewId, locked: bool },
        SelectionOffer = 12 { kind: SelectionKind, serial: u32, mimes: Vec<String> },
        SelectionWithdraw = 13 { kind: SelectionKind, serial: u32 },
        SelectionRead = 14 { kind: SelectionKind, mime: String, fd: OwnedFd },
        DragStart = 15 {
            view: ViewId,
            serial: u32,
            mimes: Vec<String>,
            actions: DragActions,
            icon: Option<DragIcon>,
        },
        DragStatus = 16 { view: ViewId, action: DragAction },
        DragRead = 17 { serial: u32, mime: String, fd: OwnedFd },
        DragFinish = 18 { serial: u32 },
    }
}
