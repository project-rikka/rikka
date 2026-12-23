use std::ops::{Deref, DerefMut};
use std::sync::Arc;
use std::sync::mpsc::{self, Receiver};
use std::time::{Duration, Instant};

use rikka_embed::{Embed, EmbedBuilder, embed_view};
use rikka_picture::SharedGpu;
use rikka_renderer::Scene;
use rikka_test_display::{Canvas, Client};
use rikka_theme::Theme;
use rikka_types::Size;
use rikka_ui::{Element, Event, Rendering, State, Styled, TypedUi};
use rikka_wayland_client::wl_compositor::WlCompositor;
use rikka_wayland_client::wl_seat::WlSeat;
use rikka_wayland_client::wl_shm::Format;
use rikka_wayland_client::wl_surface::WlSurface;
use rikka_wayland_client::xdg_popup::XdgPopup;
use rikka_wayland_client::xdg_positioner::XdgPositioner;
use rikka_wayland_client::xdg_surface::XdgSurface;
use rikka_wayland_client::xdg_toplevel::XdgToplevel;
use rikka_wayland_client::xdg_wm_base::XdgWmBase;
use rikka_wayland_client::{
    Queue, wl_callback, wl_keyboard, wl_pointer, xdg_popup, xdg_surface, xdg_toplevel, xdg_wm_base,
};

const PATIENCE: Duration = Duration::from_secs(5);

#[derive(State)]
struct Shown {
    #[untracked]
    embed: Embed,
}

fn shown(shown: &Shown) -> Element {
    Element::new(embed_view(&shown.embed).fill())
}

pub(crate) struct Pane {
    ui: TypedUi<Shown>,
    embed: Embed,
    changes: Receiver<()>,
}

impl Pane {
    pub(crate) fn new(size: (f32, f32)) -> Pane {
        Pane::showing(Embed::builder(), size)
    }

    pub(crate) fn showing(builder: EmbedBuilder, (width, height): (f32, f32)) -> Pane {
        let embed = builder
            .gpu(SharedGpu {
                primary_node: None,
                render_node: None,
                texture_formats: Vec::new(),
            })
            .start()
            .expect("the embedded display starts");
        let (changed, changes) = mpsc::channel();
        embed.observe(move || {
            let _ = changed.send(());
        });
        let mut ui = TypedUi::new(
            Shown {
                embed: embed.clone(),
            },
            shown,
            Theme::dark(),
        );
        ui.wakes_with(Arc::new(|| {}));
        ui.set_viewport(Size::new(width, height), 1.0);
        ui.render(Rendering::new(&mut Scene::new()).with_time(Instant::now()));
        Pane { ui, embed, changes }
    }

    pub(crate) fn embed(&self) -> &Embed {
        &self.embed
    }

    pub(crate) fn send(&mut self, event: Event) {
        self.ui.handle_event(event);
    }

    pub(crate) fn until(&self, what: &str, done: impl Fn(&Embed) -> bool) {
        while !done(&self.embed) {
            assert!(self.changes.recv_timeout(PATIENCE).is_ok(), "{what}");
        }
    }
}

#[derive(Debug, Default)]
pub(crate) struct Received {
    pub(crate) sizes: Vec<(i32, i32)>,
    pub(crate) capabilities: Vec<Vec<u8>>,
    pub(crate) popups: Vec<(i32, i32, i32, i32)>,
    pub(crate) buttons: Vec<(u32, (f64, f64))>,
    pub(crate) keys: Vec<u32>,
    pub(crate) frames: u32,
    at: (f64, f64),
}

pub(crate) struct Program {
    client: Client<Received>,
    compositor: WlCompositor,
    wm_base: XdgWmBase,
}

pub(crate) struct Window {
    surface: WlSurface,
    xdg_surface: XdgSurface,
    toplevel: XdgToplevel,
    _canvas: Canvas,
}

pub(crate) struct Menu {
    _popup: XdgPopup,
    _surface: XdgSurface,
}

impl Window {
    pub(crate) fn close(&self) {
        self.toplevel.destroy();
        self.xdg_surface.destroy();
        self.surface.destroy();
    }

    pub(crate) fn ask_frame(&self) {
        let _callback = self.surface.frame();
        self.surface.commit();
    }
}

impl Program {
    pub(crate) fn start(embed: &Embed) -> Program {
        let mut client = Client::connect_to(embed.socket(), listen);
        let seat: WlSeat = client.global(9);
        let _pointer = seat.get_pointer();
        let _keyboard = seat.get_keyboard();
        client.roundtrip();
        Program {
            compositor: client.global(6),
            wm_base: client.global(6),
            client,
        }
    }

    pub(crate) fn open(&mut self, title: &str) -> Window {
        self.open_at_least(title, (0, 0))
    }

    pub(crate) fn open_at_least(&mut self, title: &str, (across, down): (i32, i32)) -> Window {
        let surface = self.compositor.create_surface();
        let xdg_surface = self.wm_base.get_xdg_surface(&surface);
        let toplevel = xdg_surface.get_toplevel();
        toplevel.set_title(title);
        toplevel.set_min_size(across, down);
        surface.commit();
        self.client.until("the window is configured", |received| {
            !received.sizes.is_empty()
        });
        let (width, height) = *self.received.sizes.last().expect("a size");
        let canvas = self.canvas(width, height, Format::Argb8888);
        surface.attach(Some(&canvas.buffer), 0, 0);
        surface.damage_buffer(0, 0, width, height);
        surface.commit();
        self.roundtrip();
        Window {
            surface,
            xdg_surface,
            toplevel,
            _canvas: canvas,
        }
    }

    pub(crate) fn popup(
        &mut self,
        window: &Window,
        (width, height): (i32, i32),
        (x, y, across, down): (i32, i32, i32, i32),
        describe: impl FnOnce(&XdgPositioner),
    ) -> Menu {
        let positioner = self.wm_base.create_positioner();
        positioner.set_size(width, height);
        positioner.set_anchor_rect(x, y, across, down);
        describe(&positioner);
        let surface = self.compositor.create_surface();
        let xdg_surface = self.wm_base.get_xdg_surface(&surface);
        let popup = xdg_surface.get_popup(Some(&window.xdg_surface), &positioner);
        surface.commit();
        self.client.until("the menu is configured", |received| {
            !received.popups.is_empty()
        });
        Menu {
            _popup: popup,
            _surface: xdg_surface,
        }
    }
}

impl Deref for Program {
    type Target = Client<Received>;

    fn deref(&self) -> &Client<Received> {
        &self.client
    }
}

impl DerefMut for Program {
    fn deref_mut(&mut self) -> &mut Client<Received> {
        &mut self.client
    }
}

fn listen(queue: &mut Queue<Received>) {
    queue.on::<XdgWmBase>(|_: &mut Received, wm_base, event| {
        if let xdg_wm_base::Event::Ping { serial } = event {
            wm_base.pong(serial);
        }
    });
    queue.on::<XdgSurface>(|_: &mut Received, surface, event| {
        if let xdg_surface::Event::Configure { serial } = event {
            surface.ack_configure(serial);
        }
    });
    queue.on::<XdgToplevel>(|received: &mut Received, _, event| match event {
        xdg_toplevel::Event::Configure { width, height, .. } => {
            received.sizes.push((width, height));
        }
        xdg_toplevel::Event::WmCapabilities { capabilities } => {
            received.capabilities.push(capabilities);
        }
        _ => {}
    });
    queue.on::<XdgPopup>(|received: &mut Received, _, event| {
        if let xdg_popup::Event::Configure {
            x,
            y,
            width,
            height,
        } = event
        {
            received.popups.push((x, y, width, height));
        }
    });
    queue.on::<wl_pointer::WlPointer>(|received: &mut Received, _, event| match event {
        wl_pointer::Event::Enter {
            surface_x,
            surface_y,
            ..
        }
        | wl_pointer::Event::Motion {
            surface_x,
            surface_y,
            ..
        } => received.at = (surface_x, surface_y),
        wl_pointer::Event::Button { button, .. } => {
            let at = received.at;
            received.buttons.push((button, at));
        }
        _ => {}
    });
    queue.on::<wl_keyboard::WlKeyboard>(|received: &mut Received, _, event| {
        if let wl_keyboard::Event::Key { key, .. } = event {
            received.keys.push(key);
        }
    });
    queue.on::<wl_callback::WlCallback>(|received: &mut Received, _, event| {
        if let wl_callback::Event::Done { .. } = event {
            received.frames += 1;
        }
    });
}
