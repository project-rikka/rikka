use std::collections::HashMap;
use std::io;
use std::os::fd::AsFd as _;
use std::sync::Arc;
use std::time::{Duration, Instant};

use rikka_blur::{Glass, ShadowCasting};
use rikka_nt_graphics::Frame;
use rikka_nt_kernel::subsystem::program_name;
use rikka_nt_shared::{Mutex, Private};
use rikka_wayland::{Display, EventLoop, Host};
use rikka_wayland_client::Route;
use rikka_wayland_client::rikka_caption_manager_v1::RikkaCaptionManagerV1;
use rikka_wayland_client::rikka_placement_manager_v1::RikkaPlacementManagerV1;
use rikka_wayland_client::rikka_placement_v1::{self, RikkaPlacementV1};
use rikka_wayland_client::wl_buffer::{self, WlBuffer};
use rikka_wayland_client::wl_callback::{self, WlCallback};
use rikka_wayland_client::wl_compositor::WlCompositor;
use rikka_wayland_client::wl_output::{self, WlOutput};
use rikka_wayland_client::wl_shm::WlShm;
use rikka_wayland_client::wp_color_management_output_v1::{self, WpColorManagementOutputV1};
use rikka_wayland_client::wp_color_manager_v1::WpColorManagerV1;
use rikka_wayland_client::wp_image_description_info_v1::WpImageDescriptionInfoV1;
use rikka_wayland_client::wp_image_description_v1::WpImageDescriptionV1;
use rikka_wayland_client::wp_presentation::{self, WpPresentation};
use rikka_wayland_client::wp_presentation_feedback::WpPresentationFeedback;
use rikka_wayland_client::wp_viewporter::WpViewporter;
use rikka_wayland_client::xdg_activation_token_v1::{self, XdgActivationTokenV1};
use rikka_wayland_client::xdg_activation_v1::XdgActivationV1;
use rikka_wayland_client::xdg_popup::{self, XdgPopup};
use rikka_wayland_client::xdg_surface::{self, XdgSurface};
use rikka_wayland_client::xdg_toplevel::{self, XdgToplevel};
use rikka_wayland_client::xdg_wm_base::{self, XdgWmBase};
use rikka_wayland_client::zwlr_layer_shell_v1::ZwlrLayerShellV1;
use rikka_wayland_client::zwp_linux_dmabuf_v1::{self, ZwpLinuxDmabufV1};
use rikka_wayland_client::zxdg_decoration_manager_v1::ZxdgDecorationManagerV1;
use rikka_wayland_client::zxdg_output_manager_v1::ZxdgOutputManagerV1;
use rikka_wayland_client::zxdg_output_v1::{self, ZxdgOutputV1};
use rikka_worker::EventFd;
use rustc_hash::FxHashMap;

use super::awake::Awake;
use super::colors::Colors;
use super::dragging::Dragging;
use super::floating::Scrim;
use super::moments::Moments;
use super::pictures::{Gallery, Tools, Wall, of_wall_key, wall_key};
use super::seat::Seat;
use super::stretch::{Stretch, size_asked};
use super::toplevel::{Asked, Opening, Place, Shell, Shown};
use super::writing::Writing;
use super::{Command, Features, Keyboard, Link, PlacedLayer, Role, Standing};
use crate::geometry::{Point, Rect};
use crate::input::{self, Hold};
use crate::metrics::Screen;
use crate::session::Session;
use crate::worlds::Fineness;

const THREAD_NAME: &str = "rikka-nt-display";
const DRAWING_PAUSE: Duration = Duration::from_millis(8);

pub(super) type Error = Box<dyn std::error::Error + Send + Sync>;

#[derive(Debug)]
pub(super) struct Globals {
    pub(super) compositor: WlCompositor,
    pub(super) shell: XdgWmBase,
    pub(super) shm: WlShm,
    pub(super) decorations: Option<ZxdgDecorationManagerV1>,
    pub(super) app_id: String,
    pub(super) glass: Option<Glass>,
    pub(super) shadows: Option<ShadowCasting>,
    pub(super) captions: Option<RikkaCaptionManagerV1>,
    pub(super) placements: Option<RikkaPlacementManagerV1>,
    activation: Option<XdgActivationV1>,
    pub(super) viewporter: Option<WpViewporter>,
    pub(super) layers: Option<ZwlrLayerShellV1>,
    pub(super) gallery: Option<Gallery>,
    route: Route,
}

#[derive(Debug)]
pub(super) struct State {
    pub(super) globals: Globals,
    pub(super) windows: HashMap<u32, Shown>,
    standings: FxHashMap<u32, Standing>,
    leaving: Vec<Shown>,
    pub(super) outside: Option<Scrim>,
    pub(super) seat: Seat,
    pub(super) writing: Writing,
    pub(super) dragging: Dragging,
    awake: Awake,
    colors: Option<Colors>,
    moments: Moments,
    screen: Screen,
    logical_size: Option<(i32, i32)>,
    modifiers: Vec<(u32, u64)>,
    drawing_since: Option<Instant>,
}

pub(super) fn start() -> Result<(Arc<Link>, Features), Error> {
    let _private = Private::enter();
    let display = Display::from_env()?;
    let mut events = display.event_loop::<State>();
    listen(&mut events);
    let route = events.route();
    let host = Host::read_by_owner(display.clone());
    let globals = Globals {
        compositor: display.bind_on(&route, 4..=6)?,
        shell: display.bind_on(&route, 1..=6)?,
        shm: display.bind_on(&route, 1..=1)?,
        decorations: display.bind_optional_on(&route, 1..=1),
        app_id: app_id(),
        glass: Glass::bind(&host),
        shadows: ShadowCasting::bind(&host),
        captions: display.bind_optional_on(&route, 1..=1),
        placements: display.bind_optional_on(&route, 1..=1),
        activation: display.bind_optional_on(&route, 1..=1),
        viewporter: display.bind_optional_on(&route, 1..=1),
        layers: display.bind_optional_on(&route, 4..=4),
        gallery: Gallery::new(&display, &route),
        route: route.clone(),
    };
    let outputs: Vec<WlOutput> = display.bind_all(&route, 4);
    let measures: Option<ZxdgOutputManagerV1> = display.bind_optional_on(&route, 2..=3);
    if let (Some(measures), Some(first)) = (measures, outputs.first()) {
        measures.get_xdg_output(first);
    }
    let seat = Seat::new(&display, &route, &globals);
    let mut state = State {
        writing: Writing::new(&display, &route, seat.wayland()),
        dragging: Dragging::new(&display, &route, seat.wayland()),
        awake: Awake::new(&display, &route),
        seat,
        colors: Colors::new(&display, &route),
        moments: Moments::new(&display, &route),
        globals,
        windows: HashMap::new(),
        standings: FxHashMap::default(),
        leaving: Vec::new(),
        outside: None,
        screen: super::HEADLESS,
        logical_size: None,
        modifiers: Vec::new(),
        drawing_since: None,
    };
    events.roundtrip(&mut state)?;
    if let Some(colors) = &mut state.colors {
        const QUESTIONS: usize = 2;
        if let Some(output) = outputs.first() {
            colors.watch(output);
        }
        for _ in 0..QUESTIONS {
            events.roundtrip(&mut state)?;
        }
        if let Some(colors) = &mut state.colors {
            colors.prepare();
        }
        events.roundtrip(&mut state)?;
    }
    let (screen, fineness) = state.measured();
    state.screen = screen;
    let (_, woken) = rikka_worker::event_fd()?;
    let notifier = woken.as_fd().try_clone_to_owned()?;
    let spaces = state.colors.as_ref().map_or_else(Vec::new, Colors::spaces);
    let (link, features) = {
        let _shared = Private::leave();
        let link = Arc::new(Link {
            shared: Mutex::default(),
            notifier: notifier.into(),
        });
        let features = Features {
            screen,
            fineness,
            modifiers: state.modifiers.clone(),
            spaces: spaces.clone(),
            is_headless: false,
        };
        (link, features)
    };
    link.notifier.leave_copy()?;
    let shared = link.clone();
    rikka_nt_shared::spawn(
        std::thread::Builder::new().name(THREAD_NAME.to_owned()),
        move || {
            let _private = Private::enter();
            if let Err(error) = run(&mut events, &mut state, &shared, &woken) {
                tracing::error!(%error, "display connection lost");
                input::display_lost();
            }
        },
    )?;
    Ok((link, features))
}

fn app_id() -> String {
    program_name().to_lowercase()
}

fn listen(events: &mut EventLoop<State>) {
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
                refresh: refresh.max(1) as u32,
            };
        }
    });
    events.on::<ZxdgOutputV1>(|state, _, event| {
        if let zxdg_output_v1::Event::LogicalSize { width, height } = event {
            state.logical_size = Some((width, height));
        }
    });
    events.on::<WlBuffer>(|state, buffer, event| {
        if matches!(event, wl_buffer::Event::Release) {
            for shown in state.windows.values_mut() {
                if shown.release(&buffer) {
                    break;
                }
            }
        }
    });
    events.on::<ZwpLinuxDmabufV1>(|state, _, event| {
        if let zwp_linux_dmabuf_v1::Event::Modifier {
            format,
            modifier_hi,
            modifier_lo,
        } = event
        {
            let modifier = u64::from(modifier_hi) << 32 | u64::from(modifier_lo);
            state.modifiers.push((format, modifier));
        }
    });
    events.on::<WpPresentation>(|state, _, event| {
        if let wp_presentation::Event::ClockId { clk_id } = event {
            state.moments.learn_clock(clk_id);
        }
    });
    events.on::<WpPresentationFeedback>(|state, feedback, event| {
        state.moments.told(&feedback, &event);
    });
    events.on::<WpColorManagerV1>(|state, _, event| {
        if let Some(colors) = &mut state.colors {
            colors.learn(event);
        }
    });
    events.on::<WpColorManagementOutputV1>(|state, _, event| {
        if let (Some(colors), wp_color_management_output_v1::Event::ImageDescriptionChanged) =
            (&state.colors, event)
        {
            colors.ask();
        }
    });
    events.on::<WpImageDescriptionV1>(|state, description, event| {
        let colors = state.colors.as_mut();
        if colors.is_some_and(|colors| colors.described(&description, &event)) {
            state.tint_again();
        }
    });
    events.on::<WpImageDescriptionInfoV1>(|state, _, event| {
        let light = state
            .colors
            .as_mut()
            .and_then(|colors| colors.informed(&event));
        if let Some(light) = light {
            {
                let _shared = Private::leave();
                if let Ok(session) = Session::current() {
                    session.see_light(light);
                }
            }
            state.tint_again();
        }
    });
    events.on::<WlCallback>(|state, callback, event| {
        if let Some(key) = callback.key::<u64>() {
            let (window, target) = of_wall_key(key);
            let refresh = state.refresh();
            if let Some(shown) = state.windows.get_mut(&window)
                && let Some(wall) = shown.walls.get_mut(&target)
            {
                wall.taken(refresh);
            }
            return;
        }
        if let (Some(window), wl_callback::Event::Done { .. }) = (callback.key::<u32>(), event)
            && let Some(shown) = state.windows.get_mut(&window)
        {
            shown.awaits_frame = false;
        }
    });
    events.on::<XdgSurface>(|state, xdg, event| {
        if let (Some(window), xdg_surface::Event::Configure { serial }) = (xdg.key::<u32>(), event)
        {
            state.configured(window, serial);
        }
    });
    events.on::<XdgToplevel>(|state, toplevel, event| {
        let Some(window) = toplevel.key::<u32>() else {
            return;
        };
        match event {
            xdg_toplevel::Event::Configure {
                width,
                height,
                states,
            } => {
                if let Some(shown) = state.windows.get_mut(&window) {
                    shown.asked = asked(width, height, &states);
                }
            }
            xdg_toplevel::Event::Close => input::close_requested(window),
            _ => {}
        }
    });
    events.on::<RikkaPlacementV1>(|state, placement, event| {
        if let (Some(window), rikka_placement_v1::Event::Moved { serial, x, y }) =
            (placement.key::<u32>(), event)
        {
            state.moved(window, serial, Point { x, y });
        }
    });
    events.on::<XdgActivationTokenV1>(|state, token, event| {
        if let xdg_activation_token_v1::Event::Done { token: name } = event {
            let shown = token
                .key::<u32>()
                .and_then(|window| state.windows.get(&window));
            if let (Some(activation), Some(shown)) = (&state.globals.activation, shown) {
                activation.activate(&name, &shown.surface);
            }
            token.destroy();
        }
    });
    events.on::<XdgPopup>(|_, popup, event| {
        if let (Some(window), xdg_popup::Event::PopupDone) = (popup.key::<u32>(), event) {
            input::popup_dismissed(window);
        }
    });
    super::floating::listen(events);
    Seat::listen(events);
    Writing::listen(events);
    Dragging::listen(events);
}

fn seen_screen() -> Option<Screen> {
    let _shared = Private::leave();
    Some(Session::current().ok()?.display.screen())
}

fn asked(width: i32, height: i32, states: &[u8]) -> Asked {
    let states: Vec<u32> = states
        .as_chunks()
        .0
        .iter()
        .map(|state| u32::from_ne_bytes(*state))
        .collect();
    let has = |state: xdg_toplevel::State| states.contains(&u32::from(state));
    Asked {
        width,
        height,
        is_maximized: has(xdg_toplevel::State::Maximized),
        is_fullscreen: has(xdg_toplevel::State::Fullscreen),
        is_resized: has(xdg_toplevel::State::Resizing),
        is_active: has(xdg_toplevel::State::Activated),
    }
}

fn run(
    events: &mut EventLoop<State>,
    state: &mut State,
    link: &Link,
    woken: &EventFd,
) -> Result<(), Error> {
    loop {
        events.dispatch_pending(state)?;
        let (commands, damage) = {
            let _shared = Private::leave();
            let mut shared = link.shared.lock();
            let is_finished = std::mem::take(&mut shared.wants_flush);
            let damage = if !shared.damage.is_empty() && state.is_due(is_finished) {
                std::mem::take(&mut shared.damage)
            } else {
                FxHashMap::default()
            };
            (std::mem::take(&mut shared.commands), damage)
        };
        for command in commands {
            state.obey(command);
        }
        state.take_damage(damage);
        let now = Instant::now();
        state.seat.repeat(now);
        state.dragging.repeat(now);
        let wait = state.present()?;
        let hung = state.hang_due(now);
        let until = [
            wait,
            hung,
            state.seat.repeat_due(),
            state.dragging.repeat_due(),
        ];
        let until = until.into_iter().flatten().min();
        events.flush()?;
        let timeout = until.map(|until| until.saturating_duration_since(Instant::now()));
        let has_events = woken.wait_readable(events.as_fd(), timeout)?;
        woken.drain();
        if has_events {
            events.blocking_dispatch(state, |_| Ok::<_, io::Error>(true))?;
        }
    }
}

impl Globals {
    pub(super) fn route(&self) -> &Route {
        &self.route
    }
}

impl State {
    fn tint_again(&mut self) {
        let Some(colors) = &mut self.colors else {
            return;
        };
        let walls = self.windows.values_mut();
        for wall in walls.flat_map(|shown| shown.walls.values_mut()) {
            wall.tint_again(colors);
        }
    }

    fn measured(&self) -> (Screen, Fineness) {
        let screen = self.screen;
        let Some((width, height)) = self
            .logical_size
            .filter(|(width, height)| *width > 0 && *height > 0)
        else {
            return (screen, Fineness::default());
        };
        let is_turned = (width > height) != (screen.width > screen.height);
        let screen = if is_turned {
            Screen {
                width: screen.height,
                height: screen.width,
                ..screen
            }
        } else {
            screen
        };
        (screen, Fineness::between(width, screen.width))
    }

    fn parent_toplevel(&self, owner: u32) -> Option<XdgToplevel> {
        match &self.windows.get(&owner)?.shell {
            Shell::Toplevel { toplevel, .. } => Some(toplevel.clone()),
            Shell::Popup { .. } | Shell::Floating(_) => None,
        }
    }

    fn hear_outside(&mut self) {
        match &self.outside {
            Some(outside) => outside.take_presses(),
            None => self.outside = Scrim::outside(&self.globals),
        }
    }

    fn relation(&self, window: u32) -> Option<(XdgToplevel, u32)> {
        let is_below = |owner: &&u32| {
            let above = self.standings.get(*owner);
            above.is_none_or(|above| !above.owners.contains(&window))
        };
        let owners = self.standings.get(&window)?.owners.iter();
        owners
            .filter(is_below)
            .find_map(|owner| Some((self.parent_toplevel(*owner)?, *owner)))
    }

    fn place(&self, window: u32) -> Place {
        let Some((parent, owner)) = self.relation(window) else {
            return Place::default();
        };
        let corner = |window: u32| Some(self.standings.get(&window)?.corner);
        let standing = self.standings.get(&window);
        let chosen = standing.filter(|standing| standing.is_chosen);
        let position = chosen.and_then(|standing| {
            let from = corner(owner)?;
            Some(Point {
                x: standing.corner.x.saturating_sub(from.x),
                y: standing.corner.y.saturating_sub(from.y),
            })
        });
        Place {
            parent: Some(parent),
            position,
        }
    }

    fn for_each_place(&mut self, tell: impl Fn(&mut Shown, &Place)) {
        for window in self.standings.keys().copied().collect::<Vec<_>>() {
            let place = self.place(window);
            if let Some(shown) = self.windows.get_mut(&window) {
                tell(shown, &place);
            }
        }
    }

    fn relate(&mut self) {
        self.for_each_place(Shown::stand);
    }

    fn moved(&mut self, window: u32, serial: u32, by: Point) {
        let (Some(shown), Some(standing)) =
            (self.windows.get(&window), self.standings.get_mut(&window))
        else {
            return;
        };
        if shown.awaits_place(serial) {
            return;
        }
        let by = Point {
            x: shown.stretch.pixels(by.x),
            y: shown.stretch.pixels(by.y),
        };
        let from = standing.corner;
        standing.corner.x += by.x;
        standing.corner.y += by.y;
        self.for_each_place(Shown::stands_at);
        input::window_moved(window, from, by);
    }

    pub(super) fn pressed_outside(&self) {
        if let Some(outside) = &self.outside {
            outside.let_presses_through(&self.globals);
        }
        for shown in self.windows.values().filter(|shown| shown.ends_outside()) {
            shown.release_keyboard();
        }
    }

    fn carries_any(&self, popup: &Shown) -> bool {
        let others = self.windows.values().chain(&self.leaving);
        others.into_iter().any(|other| popup.carries(other))
    }

    fn let_go(&mut self, mut gone: Shown) {
        if self.carries_any(&gone) {
            gone.vanish(&self.globals);
            self.leaving.push(gone);
            return;
        }
        drop(gone);
        while let Some(free) = self.leaving.iter().position(|left| !self.carries_any(left)) {
            self.leaving.remove(free);
        }
    }

    fn obey(&mut self, command: Command) {
        match command {
            Command::Show {
                window,
                role,
                title,
                contents,
            } => {
                if let Role::Floating(floating) = &role {
                    if let Some(shown) = self.windows.get_mut(&window)
                        && { shown.float() }.is_some_and(|float| float.takes_keyboard_as(floating))
                    {
                        return shown.move_float(&self.globals, contents, floating.at);
                    }
                    if floating.keyboard == Keyboard::OwnUntilPressedOutside {
                        self.hear_outside();
                    }
                }
                let opening = Opening {
                    key: window,
                    title: &title,
                    contents,
                };
                let shown = match role {
                    Role::Toplevel(standing) => {
                        self.standings.insert(window, standing);
                        Shown::toplevel(&self.globals, opening, &self.place(window))
                    }
                    Role::Popup {
                        parent,
                        at,
                        is_kept_on_screen,
                        otherwise,
                    } => match self.windows.get(&parent) {
                        Some(parent) => {
                            let at = parent.stretch.point(at);
                            let place = (at, is_kept_on_screen);
                            Shown::popup(&self.globals, opening, &parent.shell, place)
                        }
                        None => Shown::floating(&self.globals, opening, otherwise),
                    },
                    Role::Floating(floating) => Shown::floating(&self.globals, opening, floating),
                };
                self.awake.watch(window, &shown.surface);
                if let Some(replaced) = self.windows.insert(window, shown) {
                    self.let_go(replaced);
                }
                self.relate();
            }
            Command::Fit {
                window,
                contents,
                serial,
            } => {
                if let Some(shown) = self.windows.get_mut(&window) {
                    shown.fit(&self.globals, contents, serial);
                }
            }
            Command::Hide(window) => {
                self.seat.forget(window);
                self.awake.forget(window);
                if let Some(hidden) = self.windows.remove(&window) {
                    self.let_go(hidden);
                }
                self.standings.remove(&window);
                self.relate();
                if !self.windows.values().any(Shown::ends_outside) {
                    self.outside = None;
                }
            }
            Command::Stand(window, standing) => {
                self.standings.insert(window, standing);
                self.relate();
            }
            Command::Title(window, title) => {
                if let Some(Shell::Toplevel { toplevel, .. }) =
                    self.windows.get(&window).map(|shown| &shown.shell)
                {
                    toplevel.set_title(&title);
                }
            }
            Command::Arrange(window, arrangement) => {
                if let Some(shown) = self.windows.get_mut(&window) {
                    shown.arrange(arrangement);
                }
            }
            Command::StartMove(window) => {
                if let Some(toplevel) = self.parent_toplevel(window) {
                    self.seat.start_move(&toplevel);
                }
            }
            Command::StartResize(window, edge) => {
                if let Some(toplevel) = self.parent_toplevel(window) {
                    self.seat.start_resize(&toplevel, edge);
                }
            }
            Command::Pointer(pointer) => self.seat.set_pointer(&self.globals, pointer),
            Command::Demand(window) => {
                if let Some(activation) = &self.globals.activation
                    && self.windows.contains_key(&window)
                {
                    let token = activation.get_activation_token().with_key(window);
                    token.set_app_id(&self.globals.app_id);
                    token.commit();
                }
            }
            Command::Warp(window, at) => {
                if let Some(shown) = self.windows.get(&window) {
                    self.seat.warp(&shown.surface, shown.stretch.point(at));
                }
            }
            Command::Hold(window, hold, at) => {
                if let Some(shown) = self.windows.get(&window) {
                    let hold = match hold {
                        Hold::Confined(area) => Hold::Confined(shown.stretch.rect(area)),
                        hold => hold,
                    };
                    let at = shown.stretch.point(at);
                    self.seat.hold(&self.globals, &shown.surface, hold, at);
                }
            }
            Command::Attend(field) => self.writing.attend(field),
            Command::Drag(start) => {
                let (window, serial) = self.seat.grip();
                let origin = self.windows.get(&window).map(|shown| &shown.surface);
                self.dragging.start(&self.globals, origin, serial, start);
            }
            Command::CancelDrag => self.dragging.cancel(),
            Command::AnswerDrag(effect) => self.dragging.answer(effect),
            Command::FetchDrag(mime, to) => self.dragging.fetch(&mime, &to),
            Command::FinishDrag(effect) => self.dragging.finish(effect),
            Command::KeepAwake(is_wanted) => self.awake.set_wanted(is_wanted, &self.windows),
            Command::Caret(window, area) => {
                if let Some(shown) = self.windows.get(&window) {
                    self.writing.show_caret(window, shown.stretch.rect(area));
                }
            }
            Command::Picture {
                window,
                target,
                client,
                frame,
            } => self.show_picture(window, target, client, frame),
            Command::Layers {
                window,
                target,
                layers,
            } => self.arrange_layers(window, target, layers),
            Command::Parts(window, parts) => {
                if let Some(shown) = self.windows.get_mut(&window) {
                    shown.set_parts(&self.globals, parts);
                }
            }
        }
    }

    fn show_picture(&mut self, window: u32, target: u32, client: Option<Rect>, frame: Frame) {
        let globals = &self.globals;
        let (Some(gallery), Some(shown)) = (&globals.gallery, self.windows.get_mut(&window)) else {
            return;
        };
        let mut has_moved = false;
        if let Some(client) = client {
            if !shown.walls.contains_key(&target) {
                let key = wall_key(window, target);
                let wall = Wall::new(globals, gallery, &shown.surface, key);
                shown.walls.extend(wall.map(|wall| (target, wall)));
                shown.arrange_levels(globals);
            }
            let area = frame.covered.map_or(client, |[left, top, right, bottom]| {
                Rect::new(left, top, right, bottom).offset(client.origin())
            });
            if let Some(wall) = shown.walls.get_mut(&target) {
                has_moved = wall.place(area, shown.stretch);
                wall.set_client(client.origin());
            }
        }
        let Some(wall) = shown.walls.get_mut(&target) else {
            return;
        };
        let mut tools = Tools {
            gallery,
            colors: self.colors.as_mut(),
            moments: &mut self.moments,
        };
        wall.offer(&mut tools, frame);
        if has_moved {
            shown.commit_placement();
        }
    }

    fn refresh(&self) -> Duration {
        const THOUSANDTHS: f64 = 1000.0;
        Duration::from_secs_f64(THOUSANDTHS / f64::from(self.screen.refresh.max(1)))
    }

    fn hang_due(&mut self, now: Instant) -> Option<Instant> {
        let gallery = self.globals.gallery.as_ref()?;
        let mut tools = Tools {
            gallery,
            colors: self.colors.as_mut(),
            moments: &mut self.moments,
        };
        let walls = self.windows.values_mut();
        let walls = walls.flat_map(|shown| shown.walls.values_mut());
        walls
            .filter_map(|wall| wall.hang_due(&mut tools, now))
            .min()
    }

    fn arrange_layers(&mut self, window: u32, target: u32, layers: Vec<PlacedLayer>) {
        let globals = &self.globals;
        let (Some(gallery), Some(shown)) = (&globals.gallery, self.windows.get_mut(&window)) else {
            return;
        };
        let before = shown.layers.insert(target, layers).unwrap_or_default();
        let layers = &shown.layers[&target];
        if *layers == before {
            return;
        }
        for old in &before {
            if !layers.iter().any(|layer| layer.surface == old.surface) {
                shown.walls.remove(&old.surface);
            }
        }
        for layer in layers {
            if !shown.walls.contains_key(&layer.surface) {
                let key = wall_key(window, layer.surface);
                let wall = Wall::new(globals, gallery, &shown.surface, key);
                shown.walls.extend(wall.map(|wall| (layer.surface, wall)));
            }
            if let Some(wall) = shown.walls.get_mut(&layer.surface) {
                wall.place(layer.area, shown.stretch);
                wall.show_part(layer.source, layer.opacity);
            }
        }
        shown.renew_buffers();
        shown.arrange_levels(globals);
        shown.commit_placement();
    }

    pub(super) fn configured(&mut self, window: u32, serial: u32) {
        let Some(shown) = self.windows.get_mut(&window) else {
            return;
        };
        let asked = shown.asked;
        let part = shown.contents.part;
        let screen = seen_screen().unwrap_or(self.screen);
        let (width, height) = if shown.leaves_full_screen && !asked.is_exact() {
            (part.width(), part.height())
        } else {
            size_asked(&asked, screen)
        };
        shown.leaves_full_screen &= asked.is_fullscreen;
        tracing::debug!(window, ?asked, width, height, "display asks for size");
        let keeps_size =
            (width == 0 || width == part.width()) && (height == 0 || height == part.height());
        let is_new = asked != shown.told;
        shown.told = asked;
        if keeps_size {
            if Stretch::new(&asked, part.width(), part.height()) != shown.stretch {
                shown.fit(&self.globals, shown.contents.clone(), None);
            }
            shown.serial = Some(serial);
            shown.is_configured = true;
        }
        if is_new && matches!(shown.shell, Shell::Toplevel { .. }) {
            input::configured(
                window,
                input::Configured {
                    size: (!keeps_size).then_some((width, height)),
                    is_maximized: asked.is_maximized,
                    is_fullscreen: asked.is_fullscreen,
                    is_active: asked.is_active,
                    serial,
                },
            );
        }
    }

    fn is_due(&mut self, is_finished: bool) -> bool {
        let since = *self.drawing_since.get_or_insert_with(Instant::now);
        let is_due = is_finished || since.elapsed() >= DRAWING_PAUSE;
        if is_due {
            self.drawing_since = None;
        }
        is_due
    }

    fn take_damage(&mut self, damage: FxHashMap<u32, Rect>) {
        for (window, area) in damage {
            let Some(shown) = self.windows.get_mut(&window) else {
                continue;
            };
            let part = shown.contents.part;
            let area = area.intersection(&part).offset(part.origin().negated());
            if area.is_empty() {
                continue;
            }
            shown.note_drawn(area);
        }
    }

    fn present(&mut self) -> Result<Option<Instant>, Error> {
        if let Some(since) = self.drawing_since {
            return Ok(Some(since + DRAWING_PAUSE));
        }
        let globals = &self.globals;
        for (&window, shown) in &mut self.windows {
            let has_answer = shown.serial.is_some();
            let has_picture = !shown.damage.is_empty() && !shown.awaits_frame;
            if !shown.is_configured || !has_answer && !has_picture {
                continue;
            }
            if !shown.damage.is_empty() {
                if !shown.refresh_panes(globals)? {
                    continue;
                }
                let filled = shown
                    .buffers
                    .filled(&globals.shm, &globals.route, &shown.contents)?;
                let Some(buffer) = filled else {
                    continue;
                };
                shown.surface.attach(Some(&buffer), 0, 0);
                let damage = shown.damage;
                shown.surface.damage_buffer(
                    damage.left,
                    damage.top,
                    damage.width(),
                    damage.height(),
                );
                shown.damage = Rect::default();
                shown.surface.frame().set_key(window);
                shown.awaits_frame = true;
            }
            let serial = shown.serial.take();
            if let Some(serial) = serial {
                shown.acknowledge(serial);
            }
            if std::mem::take(&mut shown.is_resized) || serial.is_some() {
                shown.state_size();
            }
            shown.surface.commit();
        }
        Ok(None)
    }
}
