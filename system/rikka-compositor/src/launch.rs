use std::ffi::OsString;

use rikka_activation::{Inherited, Role, XDisplay};
use rikka_compositor_output::{
    BackgroundEffectProtocols, BackgroundEffects, CaptureProtocols, Captures, DrmLeaseProtocols,
    OutputProtocols, ShadowCasters, ShadowProtocols,
};
use rikka_compositor_pixels::SHM_FORMATS;
use rikka_compositor_reactor::Reactor;
use rikka_compositor_seat::{SeatProtocols, Seats};
use rikka_compositor_selection::SelectionProtocols;
use rikka_compositor_server::DisplayHandle;
use rikka_compositor_shell::{
    ForeignToplevelList, LayerShell, SessionLock, Shell, XdgShell, XwaylandShell,
};
use rikka_compositor_surface::{SurfaceProtocols, Surfaces};
use rikka_private_bus::PrivateBus;
use rikka_session::profile::Profile;

use crate::animation::Animations;
use crate::backend::{Backend, Extent, Headless, Kms, Nested};
use crate::capture::Capture;
use crate::context::lock_ctx;
use crate::context::{session_ctx, session_ref, switcher_ctx};
use crate::cursor::Cursor;
use crate::error::{Error, Result};
use crate::input::{Bindings, Input, PERSON_SEAT, PointerRules, compile_keymap};
use crate::logging::Journal;
use crate::night_light::NightLight;
use crate::outputs::{FALLBACK_REFRESH, Outputs};
use crate::policy::Policy;
use crate::programs;
use crate::render::{FrameScheduler, Resting, Scenes, Throttle, TimelineWatch};
use crate::selection::Selection;
use crate::session::{
    self, Desktop, FIRST_LOCKER_TIMEOUT, NiceCapability, Program, Session, SessionBus, SessionKind,
    raise_frame_loop,
};
use crate::settings::SessionSettings;
use crate::shell::Locking;
use crate::snap::Snapping;
use crate::state::{Compositor, Core};
use crate::switcher::Switcher;
use crate::wayland::{
    Leasing, Presence, SandboxProtocol, Sandboxes, Views, WindowViewProtocol, WorkspaceList,
    WorkspaceProtocol, enable_gpu_protocols,
};
use crate::windows::Windows;
use crate::x11::X11;

#[derive(Debug, PartialEq, Eq)]
enum Screens {
    Kms,
    Nested,
    Headless {
        extents: Vec<Extent>,
        millihertz: u32,
        bus: Bus,
    },
}

#[derive(Debug, PartialEq, Eq)]
enum Bus {
    Host,
    Private,
    Joined(String),
}

#[derive(Debug)]
#[must_use]
pub struct Launch {
    screens: Screens,
    profile: Profile,
    desktop: bool,
    locked: bool,
    socket: Option<String>,
    program: Vec<OsString>,
    handed: Inherited,
}

impl Launch {
    pub fn kms() -> Self {
        Self::new(Screens::Kms)
    }

    pub fn nested() -> Self {
        Self::new(Screens::Nested)
    }

    pub fn headless(extent: Extent) -> Self {
        Self::headless_displays(vec![extent])
    }

    pub fn headless_displays(extents: Vec<Extent>) -> Self {
        Self::headless_with(extents, FALLBACK_REFRESH)
    }

    pub fn headless_at(extent: Extent, millihertz: u32) -> Self {
        Self::headless_with(vec![extent], millihertz)
    }

    fn headless_with(extents: Vec<Extent>, millihertz: u32) -> Self {
        Self::new(Screens::Headless {
            extents,
            millihertz,
            bus: Bus::Host,
        })
    }

    fn new(screens: Screens) -> Self {
        let profile = match screens {
            Screens::Kms | Screens::Nested => Profile::Full,
            Screens::Headless { .. } => Profile::Simple,
        };
        Self {
            screens,
            profile,
            desktop: true,
            locked: false,
            socket: None,
            program: Vec::new(),
            handed: Inherited::default(),
        }
    }

    pub fn profile(mut self, profile: Profile) -> Self {
        self.profile = profile;
        self
    }

    pub fn desktop(mut self, starts: bool) -> Self {
        self.desktop = starts;
        self
    }

    pub fn locked(mut self, starts_locked: bool) -> Self {
        self.locked = starts_locked;
        self
    }

    pub fn socket(mut self, name: impl Into<String>) -> Self {
        self.socket = Some(name.into());
        self
    }

    pub fn program(mut self, command: Vec<OsString>) -> Self {
        self.program = command;
        self
    }

    pub fn inherit(mut self, handed: Inherited) -> Self {
        self.handed = handed;
        self
    }

    pub fn private_bus(self) -> Self {
        self.headless_bus(Bus::Private)
    }

    pub fn session_bus(self, address: impl Into<String>) -> Self {
        self.headless_bus(Bus::Joined(address.into()))
    }

    fn headless_bus(mut self, chosen: Bus) -> Self {
        if let Screens::Headless { bus, .. } = &mut self.screens {
            *bus = chosen;
        }
        self
    }

    pub fn journal(&self) -> Journal {
        match self.screens {
            Screens::Kms => Journal::Session,
            Screens::Nested => Journal::Nested,
            Screens::Headless { .. } => Journal::Headless,
        }
    }

    pub fn start(mut self) -> Result<Compositor> {
        let nice = NiceCapability::without_inheritance();
        if !matches!(self.screens, Screens::Headless { .. }) {
            nice.foretell();
        }
        let profile = self.profile;
        if self.screens == Screens::Kms {
            raise_frame_loop();
        }

        let reactor = Reactor::new().map_err(Error::EventLoop)?;
        let display = DisplayHandle::new(&reactor);
        let mut surfaces = Surfaces::new();
        surfaces.set_shm_formats(SHM_FORMATS);
        let socket = match self.handed.take_one(Role::Wayland) {
            Some(handed) => display.adopt(handed),
            None => display.listen(self.socket.as_deref()),
        }
        .map_err(Error::Socket)?;
        tracing::info!("listening on WAYLAND_DISPLAY={}", socket.name());

        let standing = standing(&self.screens, socket.name())?;
        let desktop = Desktop::new(self.journal(), socket.name());
        let program = Program::new(std::mem::take(&mut self.program));
        let mut session = Session::new(&reactor, profile, standing, desktop, program)
            .map_err(Error::EventLoop)?;
        install_protocols(&display, profile);
        let night_light = NightLight::new(&reactor, &mut session.seam);
        let mut settings = SessionSettings::start(session.seam.seam(), profile, &session.standing);
        let policy = settings
            .as_mut()
            .map_or_else(|| Policy::declared(profile), Policy::read);
        let rules = settings
            .as_ref()
            .map_or_else(PointerRules::declared, SessionSettings::pointer_rules);
        let sealed = self.locked
            && settings
                .as_ref()
                .is_none_or(SessionSettings::locks_at_login);
        let keymap = compile_keymap(policy.keymap())?;
        let mut cursor = Cursor::new();
        cursor.set_theme(rules.cursor.theme.as_deref(), rules.cursor.size);

        let mut outputs = Outputs::default();
        let mut backend: Box<dyn Backend> = match self.screens {
            Screens::Kms => Box::new(Kms::start(&reactor, &mut outputs, rules.devices(), nice)?),
            Screens::Nested => {
                Box::new(Nested::start(&reactor, &mut outputs, nice, socket.name())?)
            }
            Screens::Headless {
                extents,
                millihertz,
                ..
            } => {
                nice.leave_state_thread();
                Box::new(Headless::start(
                    &reactor,
                    &mut outputs,
                    &extents,
                    millihertz,
                )?)
            }
        };
        let bindings = Bindings::read(settings.as_ref(), backend.switches_vt());
        let mut seats = Seats::new();
        let person = seats.add(&display, PERSON_SEAT, keymap);
        let input = Input::new(rules, bindings, person);

        let syncobj = backend.syncobj_device();
        enable_gpu_protocols(&display, &mut surfaces, backend.renderer(), syncobj);
        let watch = TimelineWatch::start(&reactor, backend.renderer().timeline())
            .map_err(Error::EventLoop)?;
        let effects = BackgroundEffects::default();
        let shell = Shell::new(&display);
        let windows = Windows::new(profile, policy.window_rules(), outputs.wayland().layouts());

        let mut compositor = Compositor {
            core: Core {
                reactor: reactor.clone(),
                display,
                socket,
                profile,
                running: true,
            },
            backend,
            outputs,
            surfaces,
            shell,
            seats,
            windows,
            locking: Locking::default(),
            presence: Presence::default(),
            frames: FrameScheduler::new(&reactor),
            scenes: Scenes::new(&reactor, watch, policy.decor()),
            throttle: Throttle::new(&reactor),
            resting: Resting::new(&reactor),
            captures: Captures::new(),
            capture: Capture::default(),
            effects,
            shadows: ShadowCasters::default(),
            leasing: Leasing::default(),
            sandboxes: Sandboxes::default(),
            workspace_list: WorkspaceList::default(),
            views: Views::default(),
            cursor,
            input,
            selection: Selection::default(),
            animations: Animations::following(policy.animates()),
            snap: Snapping::default(),
            switcher: Switcher::default(),
            policy,
            settings,
            session,
            night_light,
            x11: X11::default(),
        };
        switcher_ctx!(compositor).seat_up();
        switcher_ctx!(compositor).offer_input_seams();
        reactor.each_turn(Compositor::each_turn);
        reactor.after_each(Compositor::settle);
        compositor.displays_detected();
        compositor.follow_screen_keyboard();
        compositor.start_night_light();
        let name = compositor.socket_name().to_owned();
        compositor
            .session
            .seam
            .listen(&name, self.handed.take_one(Role::Seam));
        if sealed {
            lock_ctx!(compositor).set_session_locked();
            session_ctx!(compositor).await_locker(FIRST_LOCKER_TIMEOUT);
        }
        session_ctx!(compositor).start_xwayland(handed_display(&mut self.handed));
        session_ref!(compositor).publish_session_environment();
        if self.desktop {
            session_ctx!(compositor).start_desktop();
        }
        session_ctx!(compositor).start_program();
        Ok(compositor)
    }
}

fn handed_display(handed: &mut Inherited) -> Option<XDisplay> {
    let sockets = handed.take_all(Role::X11);
    if sockets.is_empty() {
        return None;
    }
    XDisplay::adopt(sockets)
        .inspect_err(|error| tracing::warn!("ignoring the handed X11 sockets: {error}"))
        .ok()
}

fn standing(screens: &Screens, socket: &str) -> Result<SessionKind> {
    let start_bus = || {
        let directory = session::directory(socket).ok_or(Error::NoRuntimeDir)?;
        let bus = PrivateBus::builder(directory);
        match programs::prefix() {
            Some(prefix) => bus.programs(prefix),
            None => bus,
        }
        .start()
        .map_err(Error::Bus)
    };
    match screens {
        Screens::Kms => Ok(SessionKind::Login),
        Screens::Headless { bus: Bus::Host, .. } => Ok(SessionKind::Headless(None)),
        Screens::Headless {
            bus: Bus::Private, ..
        } => start_bus().map(|bus| SessionKind::Headless(Some(SessionBus::Private(bus)))),
        Screens::Headless {
            bus: Bus::Joined(address),
            ..
        } => Ok(SessionKind::Headless(Some(SessionBus::Joined(
            address.clone(),
        )))),
        Screens::Nested => start_bus().map(SessionKind::Nested),
    }
}

fn install_protocols(display: &DisplayHandle<Compositor>, profile: Profile) {
    display.install(SurfaceProtocols);
    display.install(XdgShell::new());
    display.install(LayerShell);
    display.install(SessionLock);
    display.install(ForeignToplevelList);
    display.install(XwaylandShell);
    display.install(SeatProtocols);
    display.install(OutputProtocols);
    display.install(CaptureProtocols);
    display.install(BackgroundEffectProtocols);
    display.install(ShadowProtocols);
    display.install(DrmLeaseProtocols);
    display.install(SelectionProtocols);
    display.install(SandboxProtocol);
    if profile.is_full() {
        display.install(WorkspaceProtocol);
        display.install(WindowViewProtocol);
    }
}
