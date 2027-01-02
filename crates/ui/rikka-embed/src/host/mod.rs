mod composing;
mod fitting;
mod frames;
mod gpu;
mod input;
mod pictures;
mod popups;
mod protocols;
mod selection;
mod text;
mod windows;

use std::path::PathBuf;
use std::sync::{Arc, mpsc};

use rikka_clipboard::Clipboard;
use rikka_compositor_geometry::{Logical, Point, Rect, Size};
use rikka_compositor_output::{Mode, OutputInfo, OutputProtocols, Outputs};
use rikka_compositor_pixels::SHM_FORMATS;
use rikka_compositor_reactor::Reactor;
use rikka_compositor_seat::{Keymap, KeymapNames, SeatId, SeatProtocols, Seats};
use rikka_compositor_selection::{SelectionProtocols, Selections};
use rikka_compositor_server::{DisplayHandle, Socket};
use rikka_compositor_shell::{Shell, XdgShell};
use rikka_compositor_surface::{PlacedSurface, SurfaceProtocols, Surfaces};
use rikka_compositor_types::OutputId;
use rikka_picture::SharedGpu;

use crate::embed::KeyboardLayout;
use crate::error::Result;
use crate::host::composing::Root;
use crate::host::fitting::Fit;
use crate::host::frames::Frames;
use crate::host::input::Input;
use crate::host::pictures::Pictures;
use crate::host::text::Text;
use crate::host::windows::Windows;
use crate::order::{Order, Pane};
use crate::shared::Shared;

const SEAT_NAME: &str = "seat-0";
const OUTPUT_NAME: &str = "embed-0";
const MILLIHERTZ: i32 = 60_000;

pub(crate) struct Setup {
    pub(crate) pane: Pane,
    pub(crate) least: (u32, u32),
    pub(crate) keyboard: KeyboardLayout,
    pub(crate) clipboard: Option<Clipboard>,
    pub(crate) gpu: Option<SharedGpu>,
}

pub(crate) struct Host {
    shared: Arc<Shared>,
    reactor: Reactor<Host>,
    display: DisplayHandle<Host>,
    socket: Socket,
    surfaces: Surfaces,
    shell: Shell,
    seats: Seats,
    selections: Selections,
    outputs: Outputs,
    clipboard: Option<Clipboard>,
    seat: SeatId,
    output: OutputId,
    fit: Fit,
    windows: Windows,
    pictures: Pictures,
    input: Input,
    text: Text,
    frames: Frames,
    roots: Vec<Root>,
    placed: Vec<PlacedSurface>,
    stale: bool,
    running: bool,
}

impl Host {
    pub(crate) fn run(setup: Setup, shared: Arc<Shared>, ready: &mpsc::Sender<Result<PathBuf>>) {
        let mut host = match Host::build(setup, shared) {
            Ok(host) => host,
            Err(error) => {
                let _ = ready.send(Err(error));
                return;
            }
        };
        if ready.send(Ok(host.socket.path().to_owned())).is_err() {
            return;
        }
        let reactor = host.reactor.clone();
        if let Err(error) = reactor.run(&mut host, |host| !host.running) {
            tracing::error!(%error, "the embedded display failed");
        }
    }

    fn build(setup: Setup, shared: Arc<Shared>) -> Result<Host> {
        let reactor = Reactor::new()?;
        let display = DisplayHandle::new(&reactor);
        display.install(SurfaceProtocols);
        display.install(XdgShell::new());
        display.install(SeatProtocols);
        display.install(SelectionProtocols);
        display.install(OutputProtocols);
        let mut surfaces = Surfaces::new();
        surfaces.set_shm_formats(SHM_FORMATS);
        gpu::offer(&display, &mut surfaces, setup.gpu.as_ref());

        let mut seats = Seats::new();
        let seat = seats.add(&display, SEAT_NAME, keymap(setup.keyboard)?);
        let fit = Fit::new(setup.pane, logical(setup.least));
        let mut outputs = Outputs::new();
        let output = outputs.connect(OUTPUT_NAME);
        outputs.publish(&display, output, described(fit.room()));

        let orders = reactor.mailbox(Host::serve)?;
        let shell = Shell::new(&display);
        let socket = display.listen(None)?;
        shared.opened(orders.clone());
        let mut host = Host {
            shared,
            reactor: reactor.clone(),
            display,
            socket,
            surfaces,
            shell,
            seats,
            selections: Selections::new(),
            outputs,
            clipboard: setup.clipboard,
            seat,
            output,
            fit,
            windows: Windows::default(),
            pictures: Pictures::new(orders),
            input: Input::default(),
            text: Text::default(),
            frames: Frames::default(),
            roots: Vec::new(),
            placed: Vec::new(),
            stale: false,
            running: true,
        };
        host.compose_text_here();
        host.follow_clipboard();
        reactor.after_each(Host::settle);
        Ok(host)
    }

    fn serve(&mut self, order: Order) {
        match order {
            Order::Place(pane) => self.place(pane),
            Order::Focused(focused) => self.set_focused(focused),
            Order::Pointer(pointer) => self.point(pointer),
            Order::Key { code, pressed } => self.key(code, pressed),
            Order::Preedit { text, cursor } => self.preedit(&text, cursor),
            Order::Commit(text) => self.commit_text(&text),
            Order::Tick(tick) => self.tick(tick),
            Order::Released(hold) => self.surfaces.release(hold),
            Order::Offered { kind, mime_types } => self.offered(kind, mime_types),
            Order::Deliver {
                kind,
                mime_type,
                fd,
            } => self.deliver(kind, mime_type, fd),
            Order::CloseWindow(id) => self.close_window(id),
            Order::Stop => self.running = false,
        }
    }

    fn place(&mut self, pane: Pane) {
        if self.fit.place(pane) {
            self.refitted();
        }
    }

    fn refitted(&mut self) {
        self.outputs
            .publish(&self.display, self.output, described(self.fit.room()));
        self.stale = true;
    }

    fn settle(&mut self) {
        if self.fit.hold(self.least_size()) {
            self.refitted();
        }
        self.configure_windows();
        if std::mem::take(&mut self.stale) {
            self.compose();
        }
    }

    fn size(&self) -> Size<i32, Logical> {
        let room = self.fit.room();
        Size::new(room.width, room.height)
    }

    fn room(&self) -> Rect<i32, Logical> {
        Rect::new(Point::zero(), self.size())
    }
}

fn logical((width, height): (u32, u32)) -> Size<i32, Logical> {
    Size::new(length(width), length(height))
}

fn length(length: u32) -> i32 {
    i32::try_from(length).unwrap_or(i32::MAX)
}

fn described(pane: Pane) -> OutputInfo {
    let device = |logical: i32| length(pane.scale.pixels(logical.unsigned_abs()));
    OutputInfo {
        description: OUTPUT_NAME.to_owned(),
        make: "Rikka".to_owned(),
        model: "Embed".to_owned(),
        mode: Mode {
            size: Size::new(device(pane.width), device(pane.height)),
            refresh_millihertz: MILLIHERTZ,
        },
        scale: pane.scale,
        ..OutputInfo::default()
    }
}

fn keymap(keyboard: KeyboardLayout) -> Result<Keymap> {
    let names = KeymapNames {
        rules: String::new(),
        model: keyboard.model,
        layout: keyboard.layout,
        variant: keyboard.variant,
        options: keyboard.options,
    };
    Ok(Keymap::from_names(&names).or_else(|error| {
        tracing::warn!(%error, "using the default keymap for embedded windows");
        Keymap::from_names(&KeymapNames::default())
    })?)
}
