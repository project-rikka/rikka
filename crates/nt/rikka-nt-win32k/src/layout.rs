pub(crate) mod shared_info {
    pub(crate) const AT: usize = 0x08;
    pub(crate) const LEN: usize = 0x240;
    pub(crate) const SERVER_INFO: usize = 0x00;
    pub(crate) const HANDLES: usize = 0x08;
    pub(crate) const HANDLE_LEN: usize = 0x10;
    pub(crate) const DISPLAY_INFO: usize = 0x18;
    pub(crate) const SHARED_DELTA: usize = 0x20;
    pub(crate) const MESSAGE_SETS: usize = 0x28;
    pub(crate) const MESSAGE_SET_COUNT: usize = 33;
    pub(crate) const FORWARDED_SET: usize = 31;
}

pub(crate) mod server_info {
    pub(crate) const HAS_CAPTURE: usize = 0x1b50;
    pub(crate) const LEN: usize = 0x8000;
    pub(crate) const FLAGS: usize = 0x00;
    pub(crate) const HAS_WIDE_LETTERS: u32 = 1 << 1;
    pub(crate) const HAS_WRITERS: u32 = 1 << 2;
    pub(crate) const HAS_LOOKS: u32 = 1 << 4;
    pub(crate) const HANDLE_COUNT: usize = 0x08;
    pub(crate) const ROUTINES: usize = 0x188;
    pub(crate) const ROUTINE_COUNT: usize = 24 + 24 + 11;
    pub(crate) const SYSTEM_CLASSES: usize = 0x364;
    pub(crate) const BUTTONS: usize = 0x3a4;
    pub(crate) const BUTTON_LEN: usize = 0x28;
    pub(crate) const BUTTON_TEXT_LEN: usize = 16;
    pub(crate) const CODE_PAGES: [usize; 2] = [0x564, 0x664];
    pub(crate) const LOADER_ROUTINES: usize = 0x1d50;
    pub(crate) const LOADER_ROUTINE_COUNT: usize = 18;
    pub(crate) const FOREGROUND: usize = 0x1de0;
    pub(crate) const EVENT_CATEGORIES: usize = 0x764;
    pub(crate) const METRICS: usize = 0x768;
    pub(crate) const DPI_METRICS: usize = 0x8ec;
    pub(crate) const DPI_STEPS: usize = 0x12;
    pub(crate) const COLORS: usize = 0x11d8;
    pub(crate) const BRUSHES: usize = 0x1258;
    pub(crate) const GRAY_BRUSH: usize = 0x1350;
    pub(crate) const LAST_INPUT: usize = 0x1368;
    pub(crate) const DRAG_SCROLL_DELAY: usize = 0x1370;
    pub(crate) const LIST_SEARCH_DELAY: usize = 0x1374;
    pub(crate) const CARET_BLINK: usize = 0x1378;
    pub(crate) const WHEEL_LINES: usize = 0x137c;
    pub(crate) const RESOLUTIONS: usize = 0x13e8;
    pub(crate) const BITS_PER_PIXEL: usize = 0x1b54;
    pub(crate) const LOG_PIXELS: usize = 0x1b56;
    pub(crate) const PLANES: usize = 0x1b5a;
    pub(crate) const PIXEL_BITS: usize = 0x1b5b;
    pub(crate) const CARET_WIDTH: usize = 0x1b60;
    pub(crate) const PROCESS_DPI: usize = 0x1b66;
    pub(crate) const KEY_CHANGES: usize = 0x1b48;
}

pub(crate) mod resolution {
    pub(crate) const LEN: usize = 0x68;
    pub(crate) const DOTS_PER_INCH: usize = 0x00;
    pub(crate) const RESIZE_BORDER: usize = 0x04;
    pub(crate) const CAPTION_FONT: usize = 0x08;
    pub(crate) const MESSAGE_FONT: usize = 0x10;
    pub(crate) const MESSAGE_LETTER: usize = 0x18;
    pub(crate) const SYSTEM_LETTER: usize = 0x20;
    pub(crate) const SYSTEM_FONT: usize = 0x28;
}

pub(crate) mod handle_entry {
    pub(crate) const LEN: usize = 0x20;
    pub(crate) const OBJECT: usize = 0x00;
    pub(crate) const OWNER: usize = 0x08;
    pub(crate) const DESKTOP: usize = 0x10;
    pub(crate) const KIND: usize = 0x18;
    pub(crate) const FLAGS: usize = 0x19;
    pub(crate) const UNIQUE: usize = 0x1a;
}

pub(crate) mod class {
    pub(crate) const LEN: usize = 0x60;
    pub(crate) const ATOM: usize = 0x02;
    pub(crate) const FUNCTION: usize = 0x04;
    pub(crate) const FLAGS: usize = 0x06;
    pub(crate) const IS_ANSI: u16 = 1 << 1;
    pub(crate) const STYLE: usize = 0x08;
    pub(crate) const GLOBAL_STYLE: u32 = 0x4000;
    pub(crate) const CLASS_EXTRA: usize = 0x0c;
    pub(crate) const MENU_ANSI: usize = 0x10;
    pub(crate) const MENU_WIDE: usize = 0x18;
    pub(crate) const PROCEDURE: usize = 0x20;
    pub(crate) const MENU_NAME: usize = 0x28;
    pub(crate) const NAME: usize = 0x30;
    pub(crate) const SMALL_ICON: usize = 0x38;
    pub(crate) const INSTANCE: usize = 0x40;
    pub(crate) const BACKGROUND: usize = 0x48;
    pub(crate) const WINDOW_EXTRA: usize = 0x50;
    pub(crate) const EXTRA: usize = 0x58;
}

pub(crate) mod window {
    pub(crate) const LEN: usize = 0x180;
    pub(crate) const HANDLE: usize = 0x00;
    pub(crate) const SELF: usize = 0x08;
    pub(crate) const STATE: usize = 0x10;
    pub(crate) const STATE_VERTICAL_BAR: u32 = 1 << 1;
    pub(crate) const STATE_HORIZONTAL_BAR: u32 = 1 << 2;
    pub(crate) const STATE_CAPTION: u32 = 1 << 3;
    pub(crate) const STATE_DIALOG: u32 = 1 << 16;
    pub(crate) const STATE_SERVER_PROCEDURE: u32 = 1 << 18;
    pub(crate) const STATE_ANSI: u32 = 1 << 19;
    pub(crate) const EXTENDED_STYLE: usize = 0x18;
    pub(crate) const STYLE: usize = 0x1c;
    pub(crate) const INSTANCE: usize = 0x20;
    pub(crate) const FUNCTION: usize = 0x2a;
    pub(crate) const PARENT: usize = 0x30;
    pub(crate) const CHILD: usize = 0x38;
    pub(crate) const OWNER: usize = 0x40;
    pub(crate) const NEXT: usize = 0x48;
    pub(crate) const PREVIOUS: usize = 0x50;
    pub(crate) const RECT: usize = 0x58;
    pub(crate) const CLIENT: usize = 0x68;
    pub(crate) const PROCEDURE: usize = 0x78;
    pub(crate) const CLASS: usize = 0x80;
    pub(crate) const UPDATE: usize = 0x88;
    pub(crate) const MENU: usize = 0x98;
    pub(crate) const SYSTEM_MENU: usize = 0xa0;
    pub(crate) const REGION: usize = 0xa8;
    pub(crate) const LAST_ACTIVE: usize = 0xb0;
    pub(crate) const TITLE_LEN: usize = 0xb8;
    pub(crate) const TITLE_CAPACITY: usize = 0xbc;
    pub(crate) const TITLE: usize = 0xc0;
    pub(crate) const EXTRA_LEN: usize = 0xc8;
    pub(crate) const INPUT_CONTEXT: usize = 0xd0;
    pub(crate) const USER_DATA: usize = 0xd8;
    pub(crate) const TRAITS: usize = 0xe8;
    pub(crate) const TRAIT_SHELL_MANAGED: u32 = 1 << 6;
    pub(crate) const TRAIT_APP_FRAME: u32 = 1 << 7;
    pub(crate) const BAND: usize = 0xec;
    pub(crate) const THEME: usize = 0xf0;
    pub(crate) const DPI: usize = 0x11c;
    pub(crate) const DPI_CONTEXT: usize = 0x120;
    pub(crate) const EXTRA: usize = 0x128;
    pub(crate) const IDENTIFIER: usize = 0x140;
    pub(crate) const THREAD_ID: usize = 0x148;
    pub(crate) const PROCESS_ID: usize = 0x14c;
}

pub(crate) mod input_context {
    pub(crate) const LEN: usize = 0x40;
    pub(crate) const HANDLE: usize = 0x00;
    pub(crate) const SELF: usize = 0x08;
    pub(crate) const DATA: usize = 0x18;
    pub(crate) const WINDOW: usize = 0x20;
}

pub(crate) mod menu {
    pub(crate) const LEN: usize = 0x60;
    pub(crate) const HANDLE: usize = 0x00;
    pub(crate) const SELF: usize = 0x08;
    pub(crate) const DATA: usize = 0x10;
    pub(crate) const BACKGROUND: usize = 0x18;
    pub(crate) const ITEMS: usize = 0x20;
    pub(crate) const STYLE: usize = 0x28;
    pub(crate) const ITEM_COUNT: usize = 0x2c;
    pub(crate) const HELP: usize = 0x30;
    pub(crate) const HIGHEST: usize = 0x34;
}

pub(crate) mod menu_item {
    pub(crate) const LEN: usize = 0x70;
    pub(crate) const KIND: usize = 0x00;
    pub(crate) const STATE: usize = 0x04;
    pub(crate) const IDENTIFIER: usize = 0x08;
    pub(crate) const SUBMENU: usize = 0x10;
    pub(crate) const CHECKED: usize = 0x18;
    pub(crate) const UNCHECKED: usize = 0x20;
    pub(crate) const TEXT: usize = 0x28;
    pub(crate) const TEXT_LEN: usize = 0x30;
    pub(crate) const DATA: usize = 0x38;
    pub(crate) const PLACE: usize = 0x40;
    pub(crate) const BITMAP: usize = 0x60;
}

pub(crate) mod client_info {
    pub(crate) const LOOKS: usize = 0x08;
    pub(crate) const EXPECTED_VERSION: usize = 0x10;
    pub(crate) const DESKTOP_INFO: usize = 0x20;
    pub(crate) const DESKTOP_DELTA: usize = 0x28;
    pub(crate) const CURRENT_HOOK: usize = 0x30;
    pub(crate) const HOOKS: usize = 0x38;
    pub(crate) const CALLBACK_WINDOW: usize = 0x40;
    pub(crate) const HOOK_KIND: usize = 0x58;
    pub(crate) const RECORD: usize = 0x60;
    pub(crate) const ANSWER: usize = 0x68;
    pub(crate) const KEYBOARD_LAYOUT: usize = 0x90;
    pub(crate) const CODE_PAGE: usize = 0x98;
}

pub(crate) mod desktop_info {
    pub(crate) const LEN: usize = 0x200;
    pub(crate) const IDENTITY: usize = 0x00;
    pub(crate) const WINDOW: usize = 0x08;
    pub(crate) const SHELL: usize = 0x18;
    pub(crate) const TASK_MANAGER: usize = 0x20;
    pub(crate) const PROGRAM_MANAGER: usize = 0x28;
    pub(crate) const FLAGS: usize = 0x40;
    pub(crate) const IS_COMPOSITED: u32 = 1;
}

pub(crate) mod display_info {
    pub(crate) const LEN: usize = 0x80;
    pub(crate) const MONITOR_COUNT: usize = 0x00;
    pub(crate) const PRIMARY: usize = 0x08;
    pub(crate) const FIRST: usize = 0x10;
    pub(crate) const BOUNDS: usize = 0x18;
}

pub(crate) mod monitor {
    pub(crate) const LEN: usize = 0x80;
    pub(crate) const HANDLE: usize = 0x00;
    pub(crate) const FLAGS: usize = 0x18;
    pub(crate) const IS_VISIBLE: u32 = 1;
    pub(crate) const BOUNDS: usize = 0x1c;
    pub(crate) const WORK_AREA: usize = 0x2c;
    pub(crate) const DPI: usize = 0x3c;
}
