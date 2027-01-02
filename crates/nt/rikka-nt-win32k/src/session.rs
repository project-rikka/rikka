use std::collections::HashMap;
use std::sync::OnceLock;
use std::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, Ordering};

use rikka_nt_abi::NtStatus;
use rikka_nt_abi::layout::peb;
use rikka_nt_graphics::Light;
use rikka_nt_image::Resources;
use rikka_nt_kernel::subsystem::{
    SharedMemory, User, process_environment, process_id, translated_image, window_routines,
};
use rikka_nt_shared::Mutex;

use crate::accelerators::Tables;
use crate::atoms::SYSTEM_CLASSES;
use crate::caret::Caret;
use crate::classes::{Class, ClassId};
use crate::clipboard::Clipboard;
use crate::colors::SYSTEM_COLORS;
use crate::contacts::Contacts;
use crate::cursors::Cursors;
use crate::default::FORWARDED;
use crate::display::Display;
use crate::events::EventHooks;
use crate::gdi::{Brush, Gdi, GdiObject, LogFont, SYSTEM_FONT, fonts, typography};
use crate::geometry::Rect;
use crate::handles::HandleKind;
use crate::heap::Heap;
use crate::hooks::Hooks;
use crate::immersive::ShellAccess;
use crate::input::InputState;
use crate::layout::{
    desktop_info, display_info, handle_entry, monitor, resolution, server_info, shared_info,
};
use crate::metrics::{Dots, RESOLUTION_METRICS, Screen, scaled, system_metrics};
use crate::position::WindowPosition;
use crate::services::Parameters;
use crate::shell_hooks::ShellHooks;
use crate::standing::Standing;
use crate::stations::Stations;
use crate::taskbar::Taskbar;
use crate::text::has_wide_letters;
use crate::threads::Threads;
use crate::windows::{NewWindow, STYLE_CLIP_CHILDREN, STYLE_POPUP, STYLE_VISIBLE, Windows};
use crate::worlds::{World, Worlds};
use crate::writers::Writers;

pub(crate) const HANDLE_LIMIT: usize = 0x1_0000;
const HANDLES_AT: usize = server_info::LEN;
const MESSAGE_SET_AT: usize = HANDLES_AT + HANDLE_LIMIT * handle_entry::LEN;
const MESSAGE_LIMIT: usize = 0x1_0000;
const DESKTOP_INFO_AT: usize = MESSAGE_SET_AT + MESSAGE_LIMIT / 8;
const FORWARDED_AT: usize = DESKTOP_INFO_AT + desktop_info::LEN;
const DISPLAY_INFO_AT: usize = FORWARDED_AT + MESSAGE_LIMIT / 8;
const MONITOR_AT: usize = DISPLAY_INFO_AT + display_info::LEN;
const SHARED_LEN: usize = (MONITOR_AT + monitor::LEN).next_multiple_of(0x1000);
const DESKTOP_LEN: usize = 0x200_0000;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum ShellWindow {
    Shell,
    ProgramManager,
    TaskManager,
}

impl ShellWindow {
    const ALL: [Self; 3] = [Self::Shell, Self::ProgramManager, Self::TaskManager];

    fn place(self) -> usize {
        let field = match self {
            Self::Shell => desktop_info::SHELL,
            Self::ProgramManager => desktop_info::PROGRAM_MANAGER,
            Self::TaskManager => desktop_info::TASK_MANAGER,
        };
        DESKTOP_INFO_AT + field
    }
}

pub(crate) const DESKTOP_IDENTITY: u64 = 0x1_0000;

const DESKTOP_CLASS: u16 = 0x8001;
const DESKTOP_FUNCTION: u16 = 0x029d;
const MESSAGE_FUNCTION: u16 = 0x029f;

fn resolution_of(step: usize, Dots(own): Dots) -> i32 {
    const FIRST_STEP: i32 = 72;
    const STEP: i32 = 24;
    match step {
        0 => own.into(),
        step => FIRST_STEP + STEP * step as i32,
    }
}

#[derive(Debug, Default)]
pub(crate) struct Deferred {
    pub(crate) next: u64,
    pub(crate) batches: HashMap<u64, Vec<WindowPosition>>,
}

#[derive(Debug)]
pub(crate) struct Session {
    pub(crate) shared: Worlds,
    pub(crate) desktop: Worlds,
    pub(crate) windows: Mutex<Windows>,
    pub(crate) parameters: Parameters,
    pub(crate) threads: Threads,
    pub(crate) gdi: Gdi,
    pub(crate) display: Display,
    pub(crate) input: InputState,
    pub(crate) contacts: Contacts,
    pub(crate) cursors: Cursors,
    pub(crate) caret: Mutex<Caret>,
    pub(crate) deferred: Mutex<Deferred>,
    pub(crate) accelerators: Mutex<Tables>,
    pub(crate) hooks: Hooks,
    pub(crate) taskbar: Taskbar,
    pub(crate) clipboard: Clipboard,
    pub(crate) stations: Stations,
    pub(crate) event_hooks: EventHooks,
    pub(crate) writers: Writers,
    pub(crate) shell_access: ShellAccess,
    pub(crate) shell_hooks: ShellHooks,
    root: u32,
    message_root: u32,
    monitor: u32,
    color_brushes: Vec<u32>,
    checkered_brush: u32,
    is_menu_key_pending: AtomicBool,
    pub(crate) arrangements: AtomicU32,
    is_screen_known: rikka_nt_shared::OnceLock<()>,
}

static CURRENT: OnceLock<Box<Session>> = OnceLock::new();

static CLIENT_DISPATCHER: AtomicU64 = AtomicU64::new(0);

pub(crate) const DESKTOP_PROCESS: u32 = 8;
const DESKTOP_THREAD: u32 = 12;

impl Session {
    pub(crate) fn prepare() -> Result<(), NtStatus> {
        let session = Self::new()?;
        CURRENT
            .set(Box::new(session))
            .map_err(|_| NtStatus::UNSUCCESSFUL)
    }

    pub(crate) fn current() -> Result<&'static Self, NtStatus> {
        let session = CURRENT.get().ok_or(NtStatus::UNSUCCESSFUL)?;
        Ok(session)
    }

    fn new() -> Result<Self, NtStatus> {
        let mut session = Self {
            shared: Worlds::new(SHARED_LEN)?,
            desktop: Worlds::new(DESKTOP_LEN)?,
            windows: Mutex::new(Windows::new(Heap::new(0x100..DESKTOP_LEN))),
            threads: Threads::default(),
            gdi: Gdi::new()?,
            display: Display::default(),
            input: InputState::new(),
            contacts: Contacts::default(),
            parameters: Parameters::default(),
            cursors: Cursors::new(),
            caret: Mutex::default(),
            deferred: Mutex::default(),
            accelerators: Mutex::default(),
            hooks: Hooks::default(),
            taskbar: Taskbar::default(),
            clipboard: Clipboard::default(),
            stations: Stations::new(),
            event_hooks: EventHooks::default(),
            writers: Writers::default(),
            shell_access: ShellAccess::default(),
            shell_hooks: ShellHooks::default(),
            root: 0,
            message_root: 0,
            monitor: 0,
            color_brushes: Vec::new(),
            checkered_brush: 0,
            is_menu_key_pending: AtomicBool::new(false),
            arrangements: AtomicU32::new(1),
            is_screen_known: rikka_nt_shared::OnceLock::new(),
        };
        session.color_brushes = SYSTEM_COLORS
            .iter()
            .map(|color| session.gdi.shared_brush(*color))
            .collect();
        session.checkered_brush = session.gdi.shared_checkered_brush()?;
        session.make_roots().ok_or(NtStatus::NO_MEMORY)?;
        session.describe();
        Ok(session)
    }

    pub(crate) fn enter(&self) -> Result<(), NtStatus> {
        const FLAGS: u32 = server_info::HAS_LOOKS | server_info::HAS_WRITERS;
        static IS_IN: OnceLock<Result<(), NtStatus>> = OnceLock::new();
        *IS_IN.get_or_init(|| {
            let handles = process_environment() + peb::GDI_HANDLES as u64;
            User::new(handles).write(self.gdi.address())?;
            self.display.open();
            self.is_screen_known.get_or_init(|| {
                self.describe_screen();
                self.shared.put(server_info::FLAGS, FLAGS);
            });
            if has_wide_letters() {
                let flags = FLAGS | server_info::HAS_WIDE_LETTERS;
                self.shared.put(server_info::FLAGS, flags);
            }
            Ok(())
        })
    }

    pub(crate) fn forget_process(&self, process: u32) {
        let threads = self.threads.forget_process(process);
        for thread in threads {
            self.forget_thread(thread);
        }
        self.windows
            .lock()
            .forget_process(&self.shared, &self.desktop, process);
        self.input.subscriptions.forget_process(process);
        self.contacts.forget_process(self, process);
        self.cursors.forget_process(process);
        self.clipboard.forget_process(process);
        self.shell_access.forget_process(process);
        self.gdi.forget_process(process);
        self.display.forget_process(process);
        if self.display.is_chosen_by(process) {
            self.choose_screen(None);
        }
    }

    pub(crate) fn has_shell_window(&self) -> bool {
        let shell: u64 = self.shared.get(ShellWindow::Shell.place());
        shell != 0
    }

    pub(crate) fn set_shell_window(&self, role: ShellWindow, window: u32) {
        let windows = self.windows.lock();
        let record = windows.get(window).map_or(0, |window| window.at as u64);
        self.shared.put(role.place(), record);
    }

    fn forget_shell_window(&self, record: u64) {
        for role in ShellWindow::ALL {
            if self.shared.get::<u64>(role.place()) == record {
                self.shared.put(role.place(), 0u64);
            }
        }
    }

    pub(crate) fn remove_window(&self, window: u32) {
        let removed = {
            let mut windows = self.windows.lock();
            if let Some(window) = windows.get(window) {
                self.forget_shell_window(window.at as u64);
            }
            windows.remove(&self.shared, &self.desktop, window)
        };
        self.taskbar.window_gone(self, window);
        self.shell_hooks.forget_window(window);
        if let Some(window) = removed {
            self.gdi.remove(window.own_dc);
            if let Some((shape, _)) = window.shown_shape {
                self.gdi.remove(shape);
            }
        }
    }

    pub(crate) fn forget_thread(&self, thread: u32) {
        let record = self.threads.forget(thread);
        let abandoned: Vec<u32> = {
            let windows = self.windows.lock();
            let of_thread = windows.iter().filter(|window| window.thread == thread);
            of_thread.map(|window| window.handle).collect()
        };
        for window in abandoned {
            self.clipboard.window_gone(self, window);
            self.display.forget(window);
            self.remove_window(window);
        }
        {
            let mut windows = self.windows.lock();
            windows.attentions.forget_thread(thread);
            if let Some(record) = record {
                windows.heap.free(record);
            }
        }
        self.writers.forget_thread(self, thread);
        self.input.forget_thread(thread);
        self.hooks.forget_thread(self, thread);
        self.event_hooks.forget_thread(self, thread);
    }

    fn make_roots(&mut self) -> Option<()> {
        let screen = self.screen();
        let mut windows = self.windows.lock();
        let windows = &mut *windows;
        let class = Class {
            atom: DESKTOP_CLASS,
            base_atom: DESKTOP_CLASS,
            name: b"#32769\0".to_vec(),
            function: DESKTOP_FUNCTION,
            ..Class::default()
        };
        let class = windows
            .classes
            .insert(&self.desktop, &mut windows.heap, class)?;
        let root = |class: ClassId| NewWindow {
            standing: Standing::ORDINARY,
            app_frame: None,
            thread: DESKTOP_THREAD,
            process: DESKTOP_PROCESS,
            class,
            style: STYLE_POPUP | STYLE_VISIBLE | STYLE_CLIP_CHILDREN,
            extended_style: 0,
            instance: 0,
            parent: 0,
            owner: 0,
            rect: screen,
            identifier: 0,
            title: String::new(),
        };
        self.root = windows.insert(&self.shared, &self.desktop, root(class))?;
        windows.root = self.root;
        self.message_root = windows.insert(&self.shared, &self.desktop, root(class))?;
        for (handle, function) in [
            (self.root, DESKTOP_FUNCTION),
            (self.message_root, MESSAGE_FUNCTION),
        ] {
            windows.get_mut(handle)?.function = function;
            windows.publish(&self.desktop, handle);
        }
        self.monitor =
            windows
                .handles
                .insert(&self.shared, HandleKind::Monitor, MONITOR_AT as u64, 0, 0)?;
        Some(())
    }

    pub(crate) fn root(&self) -> u32 {
        self.root
    }

    pub(crate) fn message_root(&self) -> u32 {
        self.message_root
    }

    pub(crate) fn monitor(&self) -> u32 {
        self.monitor
    }

    pub(crate) fn dots(&self) -> Dots {
        self.display.fineness().dots(World::current())
    }

    pub(crate) fn screen(&self) -> Rect {
        let screen = self.display.screen();
        Rect::from_size(0, 0, screen.width, screen.height)
    }

    pub(crate) fn client_dispatcher(&self) -> Result<u64, NtStatus> {
        const DISPATCH_MESSAGE: usize = 21;
        let known = CLIENT_DISPATCHER.load(Ordering::Relaxed);
        if known != 0 {
            return Ok(known);
        }
        let routine = self.client_routine(DISPATCH_MESSAGE)?;
        CLIENT_DISPATCHER.store(routine, Ordering::Relaxed);
        Ok(routine)
    }

    pub(crate) fn client_routine(&self, index: usize) -> Result<u64, NtStatus> {
        User::<u64>::new(window_routines()?).at(index).read()
    }

    pub(crate) fn menu_class(&self) -> Option<ClassId> {
        const ATOM: u16 = 0x8000;
        const FUNCTION: u16 = 0x029c;
        const PROCEDURE: usize = 2;
        self.own_class(ATOM, "#32768", FUNCTION, PROCEDURE)
    }

    pub(crate) fn exchange_class(&self) -> Option<ClassId> {
        const NAME: &str = "DDEMLEvent";
        const NO_FUNCTION: u16 = 0;
        const PROCEDURE: usize = 4;
        let atom = self.windows.lock().atoms.find(NAME)?;
        self.own_class(atom, NAME, NO_FUNCTION, PROCEDURE)
    }

    fn own_class(&self, atom: u16, name: &str, function: u16, procedure: usize) -> Option<ClassId> {
        let mut windows = self.windows.lock();
        if let Some(known) = windows.classes.find(atom, 0) {
            return Some(known);
        }
        let class = Class {
            atom,
            base_atom: atom,
            name: [name.as_bytes(), b"\0"].concat(),
            process: process_id(),
            function,
            procedure: self.client_routine(procedure).ok()?,
            window_extra: 8,
            ..Class::default()
        };
        let windows = &mut *windows;
        windows
            .classes
            .insert(&self.desktop, &mut windows.heap, class)
    }

    pub(crate) fn is_menu_key_pending(&self, will_be: bool) -> bool {
        self.is_menu_key_pending.swap(will_be, Ordering::Relaxed)
    }

    pub(crate) fn color_brush(&self, index: usize) -> Option<u32> {
        self.color_brushes.get(index).copied()
    }

    pub(crate) fn system_color(&self, index: usize) -> u32 {
        self.shared.get(server_info::COLORS + index * 4)
    }

    pub(crate) fn set_system_color(&self, index: usize, color: u32) {
        let Some(brush) = self.color_brush(index) else {
            return;
        };
        self.shared.put(server_info::COLORS + index * 4, color);
        self.gdi
            .replace(brush, GdiObject::Brush(Brush::Solid(color)));
    }

    fn describe(&self) {
        let shared = &self.shared;
        shared.put(server_info::HANDLE_COUNT, HANDLE_LIMIT as u64);
        for (index, color) in SYSTEM_COLORS.into_iter().enumerate() {
            shared.put(server_info::COLORS + index * 4, color);
            let brush = u64::from(self.color_brushes[index]);
            shared.put(server_info::BRUSHES + index * 8, brush);
        }
        for table in server_info::CODE_PAGES {
            for byte in 0..=u8::MAX {
                shared.put(table + usize::from(byte), byte);
            }
        }
        shared.put(server_info::GRAY_BRUSH, u64::from(self.checkered_brush));
        shared.put(server_info::KEY_CHANGES, 1u32);
        shared.put(server_info::DRAG_SCROLL_DELAY, 50u32);
        shared.put(server_info::LIST_SEARCH_DELAY, 1000u32);
        shared.put(server_info::CARET_BLINK, 530u32);
        shared.put(server_info::WHEEL_LINES, 3u32);
        shared.put(server_info::BITS_PER_PIXEL, 32u16);
        shared.put(server_info::PLANES, 1u8);
        shared.put(server_info::PIXEL_BITS, 32u8);
        shared.put(server_info::CARET_WIDTH, 1u32);
        for at in (0..MESSAGE_LIMIT / 8).step_by(8) {
            shared.put(MESSAGE_SET_AT + at, u64::MAX);
        }
        let mut windows = self.windows.lock();
        for (index, name) in SYSTEM_CLASSES.into_iter().enumerate() {
            if !name.is_empty() {
                let atom = windows.atoms.add(name);
                shared.put(server_info::SYSTEM_CLASSES + index * 2, atom);
            }
        }
        drop(windows);
        for number in FORWARDED {
            let at = FORWARDED_AT + number as usize / 8;
            let bits: u8 = shared.get(at);
            shared.put(at, bits | 1 << (number % 8));
        }
        let desktop = |offset: usize| DESKTOP_INFO_AT + offset;
        shared.put(desktop(desktop_info::IDENTITY), DESKTOP_IDENTITY);
        let root_at = self
            .windows
            .lock()
            .get(self.root)
            .map_or(0, |window| window.at as u64);
        shared.put(desktop(desktop_info::WINDOW), root_at);
        shared.put(desktop(desktop_info::FLAGS), desktop_info::IS_COMPOSITED);
    }

    fn describe_buttons(&self) {
        const FIRST_TEXT: u16 = 800;
        const COUNT: u16 = 11;
        let image = translated_image("user32.dll");
        let resources = image
            .as_ref()
            .and_then(|image| Resources::of(image.bytes(), image.headers()));
        for index in 0..COUNT {
            let at = server_info::BUTTONS + usize::from(index) * server_info::BUTTON_LEN;
            let number = FIRST_TEXT + index;
            let text = resources.and_then(|resources| resources.text(number));
            let mut units = [0u16; server_info::BUTTON_TEXT_LEN];
            let letters = text.as_deref().unwrap_or_default().encode_utf16();
            for (unit, letter) in units
                .iter_mut()
                .zip(letters.take(server_info::BUTTON_TEXT_LEN - 1))
            {
                *unit = letter;
            }
            self.shared.put(at, units);
            let numbers = [u32::from(index) + 1, number.into()];
            self.shared.put(at + size_of_val(&units), numbers);
        }
    }

    pub(crate) fn choose_screen(&self, screen: Option<Screen>) {
        if !self.display.choose(screen) {
            return;
        }
        self.describe_screen();
        self.input.confine(self, None);
        self.tell_of_screen();
    }

    pub(crate) fn see_light(&self, light: Light) {
        tracing::debug!(?light, "screen described");
        if self.display.set_light(light) {
            self.tell_of_screen();
        }
    }

    fn tell_of_screen(&self) {
        const WM_DISPLAYCHANGE: u32 = 0x007e;
        const BITS_PER_PIXEL: u64 = 32;
        self.gdi.note_screen_change();
        let screen = self.display.screen();
        let size = (screen.height as u64) << 16 | screen.width as u64;
        let tops = self.windows.lock().top_levels();
        for top in tops {
            crate::messages::post(self, top, WM_DISPLAYCHANGE, BITS_PER_PIXEL, size);
        }
    }

    fn describe_screen(&self) {
        self.describe_buttons();
        {
            let screen = self.display.screen_in(World::Exact);
            let screen = Rect::from_size(0, 0, screen.width, screen.height);
            let mut windows = self.windows.lock();
            windows.fineness = self.display.fineness();
            for root in [self.root, self.message_root] {
                if let Some(root) = windows.get_mut(root) {
                    root.world = World::Exact;
                    (root.rect, root.client, root.normal) = (screen, screen, screen);
                }
                windows.publish(&self.desktop, root);
            }
        }
        for world in World::ALL {
            self.describe_screen_in(world);
        }
    }

    fn describe_screen_in(&self, world: World) {
        let shared = self.shared.of(world);
        let screen = self.display.screen_in(world);
        let dots = self.display.fineness().dots(world);
        shared.put(server_info::LOG_PIXELS, dots.0);
        shared.put(server_info::PROCESS_DPI, dots.0);
        let metrics = system_metrics(screen);
        for (index, value) in metrics.into_iter().enumerate() {
            let value = if RESOLUTION_METRICS.contains(&index) {
                dots.metric(index, value)
            } else {
                value
            };
            shared.put(server_info::METRICS + index * 4, value);
        }
        if self.contacts.has_screen() {
            self.contacts.note_screen(self);
        }
        for step in 0..server_info::DPI_STEPS {
            let resolution = resolution_of(step, dots);
            for (place, index) in RESOLUTION_METRICS.into_iter().enumerate() {
                let at = (step * RESOLUTION_METRICS.len() + place) * 4;
                let value = Dots(resolution as u16).metric(index, metrics[index]);
                shared.put(server_info::DPI_METRICS + at, value);
            }
        }
        let screen = Rect::from_size(0, 0, screen.width, screen.height);
        let display = |offset: usize| DISPLAY_INFO_AT + offset;
        shared.put(display(display_info::MONITOR_COUNT), 1u32);
        shared.put(display(display_info::PRIMARY), MONITOR_AT as u64);
        shared.put(display(display_info::FIRST), MONITOR_AT as u64);
        shared.put(display(display_info::BOUNDS), screen);
        let monitor = |offset: usize| MONITOR_AT + offset;
        shared.put(monitor(monitor::HANDLE), u64::from(self.monitor));
        shared.put(monitor(monitor::FLAGS), monitor::IS_VISIBLE);
        shared.put(monitor(monitor::BOUNDS), screen);
        shared.put(monitor(monitor::WORK_AREA), screen);
        shared.put(monitor(monitor::DPI), [dots.0; 2]);
    }

    pub(crate) fn desktop_info(&self) -> u64 {
        self.shared.address() + DESKTOP_INFO_AT as u64
    }

    pub(crate) fn handle_entry(index: usize) -> usize {
        HANDLES_AT + index * handle_entry::LEN
    }

    fn publish_routines(&self) -> Result<(), NtStatus> {
        const FIRST: usize = 24;
        const FIRST_OF_EITHER: usize = 48;
        let routines = User::<u64>::new(window_routines()? - (FIRST * size_of::<u64>()) as u64);
        for index in 0..server_info::ROUTINE_COUNT {
            let at = server_info::ROUTINES + index * size_of::<u64>();
            self.shared.put(at, routines.at(index).read()?);
        }
        for index in 0..server_info::LOADER_ROUTINE_COUNT {
            let at = server_info::LOADER_ROUTINES + index * size_of::<u64>();
            self.shared
                .put(at, routines.at(FIRST_OF_EITHER + index).read()?);
        }
        Ok(())
    }

    fn publish_fonts(&self) {
        for world in World::ALL {
            let shared = self.shared.of(world);
            let own = self.display.fineness().dots(world);
            for step in 0..server_info::DPI_STEPS {
                let dots = resolution_of(step, own);
                let at = server_info::RESOLUTIONS + step * resolution::LEN;
                if shared.get::<i32>(at + resolution::DOTS_PER_INCH) == dots {
                    return;
                }
                self.publish_fonts_for(shared, at, dots);
            }
        }
    }

    fn publish_fonts_for(&self, shared: &SharedMemory, at: usize, dots: i32) {
        let (height, face) = SYSTEM_FONT;
        let title = Dots(dots as u16).title_font();
        let (title_letter, _) = typography::describe_font(&fonts().realize(title));
        let title = u64::from(self.gdi.shared_font(title));
        let system = LogFont::new(scaled(height, dots), face);
        let system = fonts().realize(system);
        let (letter, metrics) = typography::describe_font(&system);
        shared.put(at + resolution::RESIZE_BORDER, 1u32);
        shared.put(at + resolution::CAPTION_FONT, title);
        shared.put(at + resolution::MESSAGE_FONT, title);
        shared.put(at + resolution::MESSAGE_LETTER, title_letter);
        shared.put(at + resolution::SYSTEM_LETTER, letter);
        shared.put(at + resolution::SYSTEM_FONT, metrics);
        shared.put(at + resolution::DOTS_PER_INCH, dots);
    }

    pub(crate) fn set_foreground(&self, window: u32) {
        self.windows.lock().foreground = window;
        self.shared.put(server_info::FOREGROUND, u64::from(window));
    }

    pub(crate) fn leave_foreground(&self, window: u32) -> bool {
        let mut windows = self.windows.lock();
        let is_there = windows.foreground == window;
        if is_there {
            windows.foreground = 0;
            self.shared.put(server_info::FOREGROUND, 0u64);
        }
        is_there
    }

    pub(crate) fn connect(&self, data: User<u8>, len: u32) -> Result<(), NtStatus> {
        if (len as usize) < shared_info::AT + shared_info::LEN {
            return Err(NtStatus::INVALID_PARAMETER);
        }
        self.publish_routines()?;
        self.publish_fonts();
        let base = self.shared.address();
        let info = data.byte_offset(shared_info::AT);
        let word = |offset: usize, value: u64| info.byte_offset(offset).cast().write(value);
        word(shared_info::SERVER_INFO, base)?;
        word(shared_info::HANDLES, base + HANDLES_AT as u64)?;
        word(shared_info::HANDLE_LEN, handle_entry::LEN as u64)?;
        word(shared_info::DISPLAY_INFO, base + DISPLAY_INFO_AT as u64)?;
        word(shared_info::SHARED_DELTA, base)?;
        for index in 0..shared_info::MESSAGE_SET_COUNT {
            let at = shared_info::MESSAGE_SETS + index * 16;
            word(at, MESSAGE_LIMIT as u64 - 1)?;
            let set = if index == shared_info::FORWARDED_SET {
                FORWARDED_AT
            } else {
                MESSAGE_SET_AT
            };
            word(at + 8, base + set as u64)?;
        }
        Ok(())
    }
}
