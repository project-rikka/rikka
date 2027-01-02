use std::collections::{BTreeMap, HashMap};
use std::io;
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::mpsc::{self, Sender};
use std::thread;
use std::time::{Duration, Instant};

use rikka_input::DeviceEvent;
use rikka_seat::{SeatEvent, SeatHost, Seats};
use rikka_sync::{Condvar, Mutex};
use rikka_syncobj::RenderNode;
use rikka_types::{CursorShape, OutputScale, TextTarget};
use rikka_wayland::{Display, EventLoop, FractionalScaleManager};
use rikka_wayland_client::wl_compositor::WlCompositor;
use rikka_wayland_client::wl_keyboard::WlKeyboard;
use rikka_wayland_client::wl_output::{self, WlOutput};
use rikka_wayland_client::wl_pointer::WlPointer;
use rikka_wayland_client::wl_registry::{self, WlRegistry};
use rikka_wayland_client::wl_seat::{self, WlSeat};
use rikka_wayland_client::wl_subcompositor::WlSubcompositor;
use rikka_wayland_client::wl_surface::WlSurface;
use rikka_wayland_client::wl_touch::WlTouch;
use rikka_wayland_client::wp_alpha_modifier_v1::WpAlphaModifierV1;
use rikka_wayland_client::wp_fractional_scale_v1::WpFractionalScaleV1;
use rikka_wayland_client::wp_linux_drm_syncobj_manager_v1::WpLinuxDrmSyncobjManagerV1;
use rikka_wayland_client::wp_single_pixel_buffer_manager_v1::WpSinglePixelBufferManagerV1;
use rikka_wayland_client::wp_viewporter::WpViewporter;
use rikka_wayland_client::xdg_surface::{self, XdgSurface};
use rikka_wayland_client::xdg_toplevel::{self, XdgToplevel};
use rikka_wayland_client::xdg_wm_base::{self, XdgWmBase};
use rikka_wayland_client::zwp_linux_dmabuf_feedback_v1::ZwpLinuxDmabufFeedbackV1;
use rikka_wayland_client::zwp_linux_dmabuf_v1::ZwpLinuxDmabufV1;
use rikka_wayland_client::zwp_pointer_constraints_v1::ZwpPointerConstraintsV1;
use rikka_wayland_client::zwp_relative_pointer_manager_v1::ZwpRelativePointerManagerV1;
use rikka_wayland_client::zwp_relative_pointer_v1::ZwpRelativePointerV1;
use rikka_wayland_client::zxdg_decoration_manager_v1::ZxdgDecorationManagerV1;
use rikka_wayland_client::zxdg_exported_v2::{self, ZxdgExportedV2};
use rikka_wayland_client::zxdg_exporter_v2::ZxdgExporterV2;
use rikka_wayland_client::zxdg_output_manager_v1::ZxdgOutputManagerV1;
use rikka_wayland_client::zxdg_output_v1::{self, ZxdgOutputV1};
use rikka_wayland_client::{Proxy as _, Route};
use rikka_worker::{EventFd, EventNotifier, event_fd};

use crate::feedback::{Formats, Gathering};
use crate::fit::Fit;
use crate::seat::Seat;
use crate::window::Window;
use crate::{Allocator, Error, Event, Piece, Result};

const NEWEST_SEAT: u32 = 9;
const THREAD: &str = "rikka-android-desktop";
const HANDLE_PATIENCE: Duration = Duration::from_secs(2);
const NODE_FOLDER: &str = "/dev/dri";

/// What the desktop looks like as a whole.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Screen {
    /// In pixels.
    pub width: i32,
    pub height: i32,
    /// How many pixels there are where programs count one.
    pub scale: f64,
    /// In thousandths of a hertz.
    pub refresh: i32,
}

pub(crate) struct ExplicitSync {
    pub(crate) manager: WpLinuxDrmSyncobjManagerV1,
    pub(crate) node: Arc<RenderNode>,
}

pub(crate) struct Globals {
    pub(crate) compositor: WlCompositor,
    pub(crate) subcompositor: WlSubcompositor,
    pub(crate) shell: XdgWmBase,
    pub(crate) viewporter: WpViewporter,
    pub(crate) pixels: WpSinglePixelBufferManagerV1,
    pub(crate) dmabuf: ZwpLinuxDmabufV1,
    pub(crate) alpha: Option<WpAlphaModifierV1>,
    pub(crate) decorations: Option<ZxdgDecorationManagerV1>,
    pub(crate) scales: Option<FractionalScaleManager>,
    pub(crate) exporter: Option<ZxdgExporterV2>,
    pub(crate) pushes: Option<ZwpRelativePointerManagerV1>,
    pub(crate) constraints: Option<ZwpPointerConstraintsV1>,
    pub(crate) explicit: Option<ExplicitSync>,
    pub(crate) woken: Arc<EventFd>,
}

enum Command {
    Open {
        window: i32,
        title: String,
        app: String,
        size: (i32, i32),
        kept: Option<(i32, i32)>,
    },
    Resize {
        window: i32,
        size: (i32, i32),
    },
    Title {
        window: i32,
        title: String,
    },
    Show {
        window: i32,
        pieces: Vec<Piece>,
    },
    Point {
        window: i32,
        shape: CursorShape,
    },
    Write {
        window: i32,
        target: Option<TextTarget>,
    },
    Hold {
        window: i32,
        is_held: bool,
    },
    Close {
        window: i32,
    },
}

struct Link {
    commands: Mutex<Vec<Command>>,
    handles: Mutex<HashMap<i32, String>>,
    exported: Condvar,
    wake: EventNotifier,
}

/// The connection to the compositor, and the thread that serves it.
#[derive(Clone)]
pub struct Desktop {
    link: Arc<Link>,
    allocator: Arc<Allocator>,
    screen: Screen,
}

impl std::fmt::Debug for Desktop {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter
            .debug_struct("Desktop")
            .field("screen", &self.screen)
            .finish_non_exhaustive()
    }
}

pub(crate) struct State {
    globals: Option<Globals>,
    pub(crate) windows: HashMap<i32, Window>,
    sizes: HashMap<i32, (i32, i32)>,
    bounds: HashMap<i32, (i32, i32)>,
    link: Arc<Link>,
    gathering: Gathering,
    formats: Option<Formats>,
    screen: Screen,
    devices: BTreeMap<u32, Seat>,
    devices_route: Route,
    seats: Seats,
    events: Sender<Event>,
}

impl State {
    pub(crate) fn tell(&self, event: Event) {
        let _ = self.events.send(event);
    }
}

impl Desktop {
    /// Connects to the compositor of the session. What happens to windows is
    /// told over `events`.
    pub fn connect(events: Sender<Event>) -> Result<Self> {
        let (tell, told) = mpsc::channel();
        thread::Builder::new()
            .name(THREAD.to_owned())
            .spawn(move || {
                let mut service = match Service::start(events) {
                    Ok(service) => service,
                    Err(error) => {
                        let _ = tell.send(Err(error));
                        return;
                    }
                };
                let _ = tell.send(Ok(service.desktop.clone()));
                if let Err(error) = service.run() {
                    tracing::error!(?error, "lost the compositor");
                }
            })?;
        told.recv().map_err(|_| Error::Gone)?
    }

    #[must_use]
    pub fn screen(&self) -> Screen {
        self.screen
    }

    #[must_use]
    pub fn allocator(&self) -> &Arc<Allocator> {
        &self.allocator
    }

    fn command(&self, command: Command) {
        self.link.commands.lock().push(command);
        if let Err(error) = self.link.wake.notify() {
            tracing::error!(%error, "failed to wake desktop thread");
        }
    }

    /// Opens a window of a wished size in pixels. With `kept` its app always
    /// draws that many, which are shown as large as the window allows.
    pub fn open(
        &self,
        window: i32,
        title: &str,
        app: &str,
        size: (i32, i32),
        kept: Option<(i32, i32)>,
    ) {
        self.command(Command::Open {
            window,
            title: title.to_owned(),
            app: app.to_owned(),
            size,
            kept,
        });
    }

    /// Gives a window another size in pixels, unless the compositor decides it.
    /// For one whose app keeps a size it is that which changes.
    pub fn resize(&self, window: i32, size: (i32, i32)) {
        self.command(Command::Resize { window, size });
    }

    /// What windows of other programs name one by, to lie over it. A window
    /// that is about to open is waited for, for a moment.
    #[must_use]
    pub fn handle(&self, window: i32) -> Option<String> {
        let until = Instant::now() + HANDLE_PATIENCE;
        let mut handles = self.link.handles.lock();
        loop {
            if let Some(handle) = handles.get(&window) {
                return Some(handle.clone());
            }
            let left = until.saturating_duration_since(Instant::now());
            if left.is_zero() {
                return None;
            }
            handles = self.link.exported.wait_timeout(handles, left).0;
        }
    }

    pub fn set_title(&self, window: i32, title: &str) {
        let title = title.to_owned();
        self.command(Command::Title { window, title });
    }

    /// Shows layers in a window, from the bottom to the top, all at once. Those
    /// that are not among them go.
    pub fn show(&self, window: i32, pieces: Vec<Piece>) {
        self.command(Command::Show { window, pieces });
    }

    pub fn close(&self, window: i32) {
        self.command(Command::Close { window });
    }

    /// Keeps the pointer where it is while it is over a window, whose app is told
    /// how far it is pushed instead, or lets it go.
    pub fn hold_pointer(&self, window: i32, is_held: bool) {
        self.command(Command::Hold { window, is_held });
    }

    /// Gives the pointer a shape while it is over a window.
    pub fn point(&self, window: i32, shape: CursorShape) {
        self.command(Command::Point { window, shape });
    }

    /// Lets the input method write where `target` says, or nowhere.
    pub fn write(&self, window: i32, target: Option<TextTarget>) {
        self.command(Command::Write { window, target });
    }
}

fn render_node(formats: &Formats) -> Result<PathBuf> {
    use std::os::unix::fs::MetadataExt as _;
    let device = formats.device.ok_or(Error::NoDevice)?;
    let nodes = std::fs::read_dir(NODE_FOLDER)?
        .flatten()
        .map(|entry| entry.path());
    let mut nodes: Vec<_> = nodes
        .filter(|path| {
            let name = path.file_name().unwrap_or_default().to_string_lossy();
            name.starts_with("renderD")
        })
        .collect();
    nodes.sort();
    let same_card = |path: &PathBuf| {
        let folder = |number: u64| {
            let (major, minor) = (rustix::fs::major(number), rustix::fs::minor(number));
            std::fs::canonicalize(format!("/sys/dev/char/{major}:{minor}/device")).ok()
        };
        let own = std::fs::metadata(path)
            .ok()
            .and_then(|found| folder(found.rdev()));
        own.is_some()
            && own
                == std::fs::canonicalize(format!(
                    "/sys/dev/char/{}:{}/device",
                    device.major, device.minor
                ))
                .ok()
    };
    let found = nodes.iter().find(|path| same_card(path)).cloned();
    found
        .or_else(|| nodes.into_iter().next())
        .ok_or(Error::NoDevice)
}

fn listen(events: &mut EventLoop<State>) {
    Seats::listen(events.queue_mut());
    listen_to_windows(events);
    events.on::<WlRegistry>(|state, registry, event| match event {
        wl_registry::Event::Global {
            name,
            interface,
            version,
        } if interface == WlSeat::INTERFACE.name => {
            state.seats.add(&registry, name, version);
            let seat: WlSeat = registry
                .via(&state.devices_route)
                .bind(name, version.min(NEWEST_SEAT));
            seat.set_key(name);
            state.devices.insert(name, Seat::default());
        }
        wl_registry::Event::GlobalRemove { name } => {
            state.seats.remove(name);
            state.devices.remove(&name);
        }
        _ => {}
    });
    events.on::<XdgWmBase>(|_, shell, event| {
        if let xdg_wm_base::Event::Ping { serial } = event {
            shell.pong(serial);
        }
    });
    events.on::<WlOutput>(|state, _, event| {
        if let wl_output::Event::Mode {
            flags,
            width,
            height,
            refresh,
        } = event
            && flags.contains(wl_output::Mode::CURRENT)
        {
            state.screen = Screen {
                width,
                height,
                refresh,
                ..state.screen
            };
        }
    });
    events.on::<ZxdgOutputV1>(|state, _, event| {
        if let zxdg_output_v1::Event::LogicalSize { width, height } = event {
            let mode = (state.screen.width, state.screen.height);
            if let Some(scale) = OutputScale::between(mode, (width, height)) {
                state.screen.scale = scale.factor();
            }
        }
    });
    events.on::<WpFractionalScaleV1>(|state, scale, event| {
        let number = scale.key::<u32>().map(|key| key as i32);
        if let Some(window) = number.and_then(|number| state.windows.get_mut(&number)) {
            window.scaling.handle_event(event);
            let scale = window.scaling.scale(|| 1).factor();
            state.rescale(scale);
        }
    });
    events.on::<ZxdgExportedV2>(|state, exported, event| {
        if let (Some(window), zxdg_exported_v2::Event::Handle { handle }) =
            (exported.key::<u32>(), event)
        {
            state.link.handles.lock().insert(window as i32, handle);
            state.link.exported.notify_all();
        }
    });
    events.on::<ZwpLinuxDmabufFeedbackV1>(|state, _, event| {
        if let Some(formats) = state.gathering.hear(event) {
            state.formats = Some(formats);
        }
    });
}

fn listen_to_devices(events: &mut EventLoop<State>) {
    events.on::<WlSeat>(|state, seat, event| {
        if let wl_seat::Event::Capabilities { capabilities } = event
            && let Some(own) = seat.key().and_then(|name| state.devices.get_mut(&name))
        {
            own.fit(&seat, capabilities);
        }
    });
    events.on::<WlPointer>(|state, pointer, event| {
        if let Some(seat) = pointer.key().and_then(|name| state.devices.get_mut(&name)) {
            let fit = fits(&state.windows, state.screen.scale);
            seat.hear_pointer(event, fit, &state.events);
        }
    });
    events.on::<ZwpRelativePointerV1>(|state, pointer, event| {
        if let Some(seat) = pointer.key().and_then(|name| state.devices.get_mut(&name)) {
            seat.hear_pushes(event, &state.events);
        }
    });
    events.on::<WlKeyboard>(|state, keyboard, event| {
        if let Some(seat) = keyboard.key().and_then(|name| state.devices.get_mut(&name)) {
            seat.hear_keyboard(event, &state.events);
        }
    });
    events.on::<WlTouch>(|state, touch, event| {
        if let Some(seat) = touch.key().and_then(|name| state.devices.get_mut(&name)) {
            let fit = fits(&state.windows, state.screen.scale);
            seat.hear_touch(event, fit, &state.events);
        }
    });
}

fn fits(windows: &HashMap<i32, Window>, scale: f64) -> impl Fn(Option<i32>) -> Fit {
    move |window| {
        let window = window.and_then(|window| windows.get(&window));
        window.map_or(Fit::whole(scale), Window::fit)
    }
}

fn listen_to_windows(events: &mut EventLoop<State>) {
    events.on::<XdgToplevel>(|state, toplevel, event| {
        let Some(window) = toplevel.key::<u32>().map(|key| key as i32) else {
            return;
        };
        match event {
            xdg_toplevel::Event::Configure {
                width,
                height,
                states,
            } => {
                if let Some(window) = state.windows.get_mut(&window) {
                    window.is_fixed = is_fixed(&states);
                }
                if width > 0 && height > 0 {
                    state.sizes.insert(window, (width, height));
                }
            }
            xdg_toplevel::Event::ConfigureBounds { width, height } if width > 0 && height > 0 => {
                state.bounds.insert(window, (width, height));
            }
            xdg_toplevel::Event::Close => state.tell(Event::Closed { window }),
            _ => {}
        }
    });
    events.on::<XdgSurface>(|state, xdg, event| {
        let xdg_surface::Event::Configure { serial } = event else {
            return;
        };
        let Some(number) = xdg.key::<u32>().map(|key| key as i32) else {
            return;
        };
        let size = state.sizes.remove(&number);
        let (Some(globals), Some(window)) = (&state.globals, state.windows.get_mut(&number)) else {
            return;
        };
        let before = window.size;
        let is_first = !window.is_configured;
        let bounds = state.bounds.get(&number).filter(|_| is_first);
        let within = |(width, height): (i32, i32)| match bounds {
            Some(bounds) => (width.min(bounds.0), height.min(bounds.1)),
            None => (width, height),
        };
        let size = size.unwrap_or_else(|| within(before));
        window.configure(globals, serial, size);
        if is_first || size != before {
            let (width, height) = window.pixels();
            state.tell(Event::Resized {
                window: number,
                width,
                height,
            });
        }
    });
}

impl SeatHost for State {
    fn seats(&mut self) -> &mut Seats {
        &mut self.seats
    }

    fn handle_event(&mut self, event: SeatEvent) {
        let SeatEvent::Input { surface, event } = event else {
            return;
        };
        let Some(window) = window_of(&surface) else {
            return;
        };
        match event {
            DeviceEvent::Preedit { text, cursor } => {
                let cursor = cursor.map_or(text.len(), |cursor| cursor.end);
                self.tell(Event::Composing {
                    window,
                    text,
                    cursor,
                });
            }
            DeviceEvent::Commit(text) => self.tell(Event::Written { window, text }),
            _ => {}
        }
    }
}

fn is_fixed(states: &[u8]) -> bool {
    use xdg_toplevel::State;
    let (states, _) = states.as_chunks::<4>();
    let mut states = states
        .iter()
        .filter_map(|state| State::try_from(u32::from_ne_bytes(*state)).ok());
    states.any(|state| !matches!(state, State::Resizing | State::Activated | State::Suspended))
}

fn unscaled((width, height): (i32, i32), scale: f64) -> (i32, i32) {
    let len = |pixels: i32| (f64::from(pixels) / scale).round().max(1.0) as i32;
    (len(width), len(height))
}

fn window_of(surface: &WlSurface) -> Option<i32> {
    surface.key::<u32>().map(|key| key as i32)
}

impl State {
    fn rescale(&mut self, scale: f64) {
        if (self.screen.scale - scale).abs() < f64::EPSILON {
            return;
        }
        self.screen.scale = scale;
        self.tell(Event::Scaled(scale));
        for (number, window) in &mut self.windows {
            window.scale = scale;
            let (width, height) = window.pixels();
            let _ = self.events.send(Event::Resized {
                window: *number,
                width,
                height,
            });
        }
    }

    fn follow_windows(&mut self) {
        for window in self.windows.values() {
            let cursor = match window.holds_pointer {
                true => CursorShape::Hidden,
                false => window.cursor,
            };
            self.seats
                .show_cursor(&window.surface, cursor, window.scaling.scale(|| 1));
        }
        let windows = &self.windows;
        self.seats
            .follow_text_targets(|surface| windows.get(&window_of(surface)?)?.text);
    }

    fn obey(&mut self, command: Command) {
        let Some(globals) = &self.globals else {
            return;
        };
        match command {
            Command::Open {
                window,
                title,
                app,
                size,
                kept,
            } => {
                let scale = self.screen.scale;
                let size = unscaled(size, scale);
                let opened = Window::new(globals, window, &title, &app, size, kept, scale);
                self.windows.insert(window, opened);
            }
            Command::Resize {
                window: number,
                size,
            } => {
                if let Some(window) = self.windows.get_mut(&number) {
                    let size = match window.keeps() {
                        true => window.keep(size),
                        false => unscaled(size, window.scale),
                    };
                    let size = match self.bounds.get(&number) {
                        Some(bounds) => (size.0.min(bounds.0), size.1.min(bounds.1)),
                        None => size,
                    };
                    if window.resize(size) {
                        let (width, height) = window.pixels();
                        self.tell(Event::Resized {
                            window: number,
                            width,
                            height,
                        });
                    }
                }
            }
            Command::Title { window, title } => {
                if let Some(window) = self.windows.get(&window) {
                    window.toplevel.set_title(&title);
                }
            }
            Command::Show { window, pieces } => match self.windows.get_mut(&window) {
                Some(window) => window.show(globals, pieces),
                None => {
                    for piece in pieces {
                        if let crate::Contents::Buffer { released, .. } = piece.contents {
                            (released.0)();
                        }
                    }
                }
            },
            Command::Point { window, shape } => {
                if let Some(window) = self.windows.get_mut(&window) {
                    window.cursor = shape;
                }
            }
            Command::Hold { window, is_held } => {
                if let Some(window) = self.windows.get_mut(&window) {
                    window.holds_pointer = is_held;
                }
                let window = self.windows.get(&window).filter(|_| is_held);
                let surface = window.map(|window| &window.surface);
                for seat in self.devices.values_mut() {
                    seat.hold(globals, &self.devices_route, surface);
                }
            }
            Command::Write { window, target } => {
                if let Some(window) = self.windows.get_mut(&window) {
                    let fit = window.fit();
                    window.text = target.map(|target| fit.place_text(target));
                }
            }
            Command::Close { window } => {
                self.windows.remove(&window);
                self.bounds.remove(&window);
                self.link.handles.lock().remove(&window);
            }
        }
    }
}

struct Service {
    events: EventLoop<State>,
    devices: EventLoop<State>,
    state: State,
    woken: Arc<EventFd>,
    desktop: Desktop,
}

impl Service {
    fn start(events: Sender<Event>) -> Result<Self> {
        let display = Display::from_env()?;
        let mut events_of = display.event_loop::<State>();
        listen(&mut events_of);
        let route = events_of.route();
        let outputs: Vec<WlOutput> = display.bind_all(&route, 4);
        let around: Option<ZxdgOutputManagerV1> = display.bind_optional_on(&route, 1..=3);
        if let Some(around) = &around {
            for output in &outputs {
                around.get_xdg_output(output);
            }
        }
        let (wake, woken) = event_fd()?;
        let link = Arc::new(Link {
            commands: Mutex::default(),
            handles: Mutex::default(),
            exported: Condvar::default(),
            wake,
        });
        let dmabuf: ZwpLinuxDmabufV1 = display.bind_on(&route, 4..=5)?;
        dmabuf.get_default_feedback();
        let seats = Seats::builder().bind(&display, &route);
        let mut devices = display.event_loop::<State>();
        listen_to_devices(&mut devices);
        display.announce_globals(&route);
        let mut state = State {
            globals: None,
            windows: HashMap::new(),
            sizes: HashMap::new(),
            bounds: HashMap::new(),
            link: Arc::clone(&link),
            gathering: Gathering::default(),
            formats: None,
            screen: Screen {
                width: 1920,
                height: 1080,
                refresh: 60_000,
                scale: 1.0,
            },
            devices: BTreeMap::new(),
            devices_route: devices.route(),
            seats,
            events,
        };
        events_of.roundtrip(&mut state)?;
        events_of.roundtrip(&mut state)?;
        devices.roundtrip(&mut state)?;
        let formats = state.formats.clone().unwrap_or_default();
        let node = render_node(&formats)?;
        let allocator = Arc::new(Allocator::open(&node, formats)?);
        let explicit = display.bind_optional_on(&route, 1..=1).map(|manager| {
            RenderNode::open(&node).map(|node| ExplicitSync {
                manager,
                node: Arc::new(node),
            })
        });
        let woken = Arc::new(woken);
        state.globals = Some(Globals {
            compositor: display.bind_on(&route, 4..=6)?,
            subcompositor: display.bind_on(&route, 1..=1)?,
            shell: display.bind_on(&route, 1..=6)?,
            viewporter: display.bind_on(&route, 1..=1)?,
            pixels: display.bind_on(&route, 1..=1)?,
            dmabuf,
            alpha: display.bind_optional_on(&route, 1..=1),
            scales: FractionalScaleManager::bind(&display, &route),
            exporter: display.bind_optional_on(&route, 1..=1),
            decorations: display.bind_optional_on(&route, 1..=1),
            pushes: display.bind_optional_on(&route, 1..=1),
            constraints: display.bind_optional_on(&route, 1..=1),
            explicit: explicit.transpose()?,
            woken: Arc::clone(&woken),
        });
        let screen = state.screen;
        Ok(Self {
            events: events_of,
            devices,
            state,
            woken,
            desktop: Desktop {
                link,
                allocator,
                screen,
            },
        })
    }

    fn run(&mut self) -> Result<()> {
        let Self {
            events,
            devices,
            state,
            woken,
            desktop,
        } = self;
        loop {
            events.dispatch_pending(state)?;
            devices.dispatch_pending(state)?;
            let now = Instant::now();
            state
                .devices
                .values_mut()
                .for_each(|seat| seat.repeat(now, &state.events));
            Seats::repeat(state, now);
            Seats::flush(state);
            for command in std::mem::take(&mut *desktop.link.commands.lock()) {
                state.obey(command);
            }
            if let Some(globals) = &state.globals {
                let mut has_freed = false;
                for window in state.windows.values_mut() {
                    has_freed |= window.release(globals);
                }
                if has_freed {
                    state.tell(Event::Released);
                }
            }
            state.follow_windows();
            let raw = state.devices.values().filter_map(Seat::repeat_due);
            let due = raw.chain(state.seats.repeat_due()).min();
            let rest = due.map(|due| due.saturating_duration_since(Instant::now()));
            events.flush()?;
            let has_events = woken.wait_readable(events.as_fd(), rest)?;
            woken.drain();
            if has_events {
                events.blocking_dispatch(state, |_| Ok::<_, io::Error>(true))?;
            }
        }
    }
}
