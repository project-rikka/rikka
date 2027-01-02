use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::task::{Wake, Waker};
use std::time::Duration;

use rikka_compositor::{Extent, Injected};
use rikka_seam::Request;
use rikka_session::{screen_keyboard, workspaces};
use rikka_wayland::{Host, Serial, SerialKind};
use rikka_wayland_client::wl_surface::WlSurface;
use rikka_wayland_client::zwlr_layer_shell_v1::Layer as Level;
use rikka_wayland_client::zwlr_layer_surface_v1::{
    Anchor, KeyboardInteractivity as Keys, ZwlrLayerSurfaceV1,
};
use rikka_wayland_client::zwp_text_input_manager_v3;
use x11rb::connection::Connection as _;
use x11rb::protocol::Event;
use x11rb::protocol::xproto::{ButtonPressEvent, ConnectionExt as _, CreateWindowAux, EventMask};
use x11rb::rust_connection::RustConnection;

use rikka_test_property::{Property, Source, StateMachine};

use crate::common::client::Client;
use crate::common::input::{A, PRESSED, Q, RELEASED, SUPER};
use crate::common::shell::{Devices, Toplevel};
use crate::common::shortcuts::Announced;
use crate::common::x11::{X11_RED, x11_window};
use crate::common::{BTN_LEFT, Harness, mapped, shows, tile};

const EXTENT: Extent = Extent {
    width: 320,
    height: 240,
};

const GREEN: [u8; 4] = [0, 255, 0, 255];
const BLUE: [u8; 4] = [255, 0, 0, 255];
const SHOWN_BLUE: [u8; 4] = [0, 0, 255, 255];
const SHOWN_RED: [u8; 4] = [255, 0, 0, 255];
const X11_BLUE: u32 = 0x0000_00ff;
const TILING: [(&str, &str); 1] = [("rikka.windows", "layout = \"tiling\"\n")];

const IDLE_AFTER: u32 = 50;

#[test]
fn tap_focuses_window() {
    let harness = Harness::headless(EXTENT);
    let mut client = harness.client();
    let _devices = client.devices();
    let below = mapped(&mut client, 1, (60, 60), GREEN);
    let above = mapped(&mut client, 2, (60, 60), GREEN);
    let (below, above) = (below.surface.id(), above.surface.id());
    client.until("keyboard focus on newest window", |recorded| {
        recorded.shell.keyboard_on == Some(above)
    });

    harness.inject(&[
        Injected::TouchDown {
            slot: 0,
            x: 52.0,
            y: 52.0,
        },
        Injected::TouchFrame,
        Injected::TouchUp { slot: 0 },
        Injected::TouchFrame,
    ]);
    client.until("keyboard focus on tapped window", |recorded| {
        recorded.shell.keyboard_on == Some(below)
    });
}

#[test]
fn virtual_keyboard_runs_binding_and_types() {
    let harness = Harness::full(EXTENT, &[]);
    let mut client = harness.client();
    let devices = client.devices();
    let window = mapped(&mut client, 1, (60, 60), GREEN);
    let id = window.surface.id();
    client.until("keyboard focus on window", |recorded| {
        recorded.shell.keyboard_on == Some(id)
    });

    let keyboard = client.virtual_keyboard(&devices.seat);
    keyboard.send_key(1, A, PRESSED);
    keyboard.send_key(2, A, RELEASED);
    client.until("typed key", |recorded| recorded.shell.keys.contains(&A));

    keyboard.send_key(3, SUPER, PRESSED);
    keyboard.send_key(4, Q, PRESSED);
    keyboard.send_key(5, Q, RELEASED);
    keyboard.send_key(6, SUPER, RELEASED);
    client.until("close requested", |recorded| {
        recorded.shell.closed.contains(&1)
    });
    assert!(
        !client.received.shell.keys.contains(&Q),
        "bound key not delivered to window"
    );
}

#[test]
fn on_demand_layer_returns_focus_on_unmap() {
    let harness = Harness::headless(EXTENT);
    let mut client = harness.client();
    let _devices = client.devices();
    let first = mapped(&mut client, 1, (60, 60), GREEN);
    let second = mapped(&mut client, 2, (60, 60), GREEN);
    let (first, second_id) = (first.surface.id(), second.surface.id());
    client.until("keyboard focus on newest window", |recorded| {
        recorded.shell.keyboard_on == Some(second_id)
    });

    let _backdrop = keyed_layer(&mut client, 3, Level::Background, Keys::OnDemand);
    let (sidebar, sidebar_layer) = keyed_layer(&mut client, 4, Level::Top, Keys::OnDemand);
    let sidebar_id = sidebar.id();
    client.until("keyboard focus on sidebar", |recorded| {
        recorded.shell.keyboard_on == Some(sidebar_id)
    });

    second.toplevel.destroy();
    second.xdg.destroy();
    second.surface.destroy();
    client.roundtrip();
    assert_eq!(
        client.received.shell.keyboard_on,
        Some(sidebar_id),
        "sidebar keeps focus when window moves away"
    );

    let (launcher, launcher_layer) = keyed_layer(&mut client, 5, Level::Overlay, Keys::Exclusive);
    let launcher_id = launcher.id();
    client.until("keyboard focus on launcher", |recorded| {
        recorded.shell.keyboard_on == Some(launcher_id)
    });
    launcher_layer.destroy();
    launcher.destroy();
    client.until("keyboard focus back on sidebar", |recorded| {
        recorded.shell.keyboard_on == Some(sidebar_id)
    });

    sidebar_layer.destroy();
    sidebar.destroy();
    client.until("keyboard focus on remaining window", |recorded| {
        recorded.shell.keyboard_on == Some(first)
    });
}

const WORKSPACES: usize = 3;

#[derive(Debug)]
enum Step {
    Map,
    Unmap(usize),
    Show(usize),
    Open(Level, Keys),
    Close(usize),
}

thread_local! {
    static SHARED: Harness = Harness::full(EXTENT, &[]);
}

struct Focusing {
    windows: Vec<(Toplevel, usize)>,
    layers: Vec<(WlSurface, ZwlrLayerSurfaceV1)>,
    _devices: Devices,
    client: Client,
    shown: usize,
    tags: u32,
}

impl Focusing {
    fn new() -> Focusing {
        let mut client = SHARED.with(|harness| {
            show_workspace(harness, 1);
            harness.client()
        });
        let devices = client.devices();
        Focusing {
            client,
            _devices: devices,
            shown: 1,
            windows: Vec::new(),
            layers: Vec::new(),
            tags: 0,
        }
    }

    fn tag(&mut self) -> u32 {
        self.tags += 1;
        self.tags
    }
}

impl StateMachine for Focusing {
    type Operation = Step;

    fn operation(&self, source: &mut Source) -> Step {
        match source.below(5) {
            1 if !self.windows.is_empty() => Step::Unmap(source.below(self.windows.len())),
            2 => Step::Show(source.int(1..=WORKSPACES)),
            3 => Step::Open(
                source.pick(&[Level::Bottom, Level::Top, Level::Overlay]),
                source.pick(&[Keys::OnDemand, Keys::Exclusive]),
            ),
            4 if !self.layers.is_empty() => Step::Close(source.below(self.layers.len())),
            _ => Step::Map,
        }
    }

    fn apply(&mut self, step: &Step) {
        match *step {
            Step::Map => {
                let tag = self.tag();
                let window = mapped(&mut self.client, tag, (60, 60), GREEN);
                self.windows.push((window, self.shown));
            }
            Step::Unmap(index) => {
                let (window, _) = self.windows.remove(index);
                window.toplevel.destroy();
                window.xdg.destroy();
                window.surface.destroy();
            }
            Step::Show(number) => {
                SHARED.with(|harness| show_workspace(harness, number));
                self.shown = number;
            }
            Step::Open(level, keys) => {
                let tag = self.tag();
                self.layers
                    .push(keyed_layer(&mut self.client, tag, level, keys));
            }
            Step::Close(index) => {
                let (surface, layer) = self.layers.remove(index);
                layer.destroy();
                surface.destroy();
            }
        }
        self.client.roundtrip();
        let Some(focused) = self.client.received.shell.keyboard_on else {
            return;
        };
        let on_layer = self
            .layers
            .iter()
            .any(|(surface, _)| surface.id() == focused);
        let on_shown_window = self
            .windows
            .iter()
            .any(|(window, workspace)| window.surface.id() == focused && *workspace == self.shown);
        assert!(
            on_layer || on_shown_window,
            "keyboard focus on {focused}, neither a layer nor a window of workspace {}",
            self.shown
        );
    }
}

#[test]
fn keyboard_focus_stays_on_layers_or_the_shown_workspace() {
    Property::new()
        .cases(48)
        .steps(1..=12)
        .check_machine(Focusing::new);
}

fn show_workspace(harness: &Harness, number: usize) {
    let _: () = harness.ask(
        Request::new(workspaces::CAPABILITY, workspaces::SHOW)
            .encode(&serde_json::json!({ "number": number })),
    );
}

#[test]
fn shown_workspace_focuses_its_window_under_an_x11_popup() {
    let harness = Harness::full(EXTENT, &[]);
    let mut client = harness.client();
    let _devices = client.devices();
    let first = mapped(&mut client, 1, (60, 60), GREEN).surface.id();
    let (x11, screen) = harness.x11();
    let _popup = x11_window(&x11, screen, (200, 20), (80, 60), &blue_popup());
    harness.frame_where(|snapshot| shows(snapshot, 240, 50, SHOWN_BLUE));
    show_workspace(&harness, 2);
    let second = mapped(&mut client, 2, (60, 60), GREEN).surface.id();
    client.until("keyboard focus on the new window", |recorded| {
        recorded.shell.keyboard_on == Some(second)
    });

    show_workspace(&harness, 1);

    client.until(
        "keyboard focus on the shown workspace's window",
        |recorded| recorded.shell.keyboard_on == Some(first),
    );
}

#[test]
fn hovered_tile_takes_keyboard_focus() {
    for composing in [false, true] {
        let harness = Harness::full(EXTENT, &TILING);
        let mut client = harness.client();
        let _devices = client.devices();
        let left = tile(&mut client, 1, GREEN).surface.id();
        let right = tile(&mut client, 2, BLUE).surface.id();
        client.until("keyboard focus on newest tile", |recorded| {
            recorded.shell.keyboard_on == Some(right)
        });
        let mut method = harness.client();
        let method_devices = method.devices();
        let _composer = composing.then(|| method.input_method(&method_devices.seat));

        harness.inject(&[Injected::PointerTo { x: 80.0, y: 120.0 }]);
        client.until(
            &format!("keyboard focus on hovered tile (composing: {composing})"),
            |recorded| recorded.shell.keyboard_on == Some(left),
        );
    }
}

#[test]
fn press_just_inside_a_tile_edge_reaches_the_tile() {
    const GAP: f64 = 8.0;
    const INSIDE: f64 = 3.0;
    let harness = Harness::full(EXTENT, &TILING);
    let mut client = harness.client();
    let _devices = client.devices();
    let left = tile(&mut client, 1, GREEN).surface.id();
    let _right = tile(&mut client, 2, BLUE);
    client.until("tiles side by side", |recorded| {
        recorded
            .shell
            .last_configure(1)
            .is_some_and(|configure| configure.width < EXTENT.width as i32 / 2)
    });
    let width = client
        .received
        .shell
        .last_configure(1)
        .map_or(0, |configure| configure.width);

    harness.click(GAP + f64::from(width) - INSIDE, 120.0);

    client.until("the tile takes the press at its edge", |recorded| {
        recorded.shell.pointer_on == Some(left) && !recorded.shell.pressed.is_empty()
    });
}

#[test]
fn closing_focused_tile_focuses_hovered_tile() {
    let harness = Harness::full(EXTENT, &TILING);
    let mut client = harness.client();
    let _devices = client.devices();
    let left = tile(&mut client, 1, GREEN).surface.id();
    let _upper = tile(&mut client, 2, BLUE);
    let newest = tile(&mut client, 3, GREEN);
    let newest_id = newest.surface.id();
    client.until("newest tile splits the column", |recorded| {
        recorded.shell.keyboard_on == Some(newest_id)
            && recorded
                .shell
                .last_configure(2)
                .is_some_and(|configure| configure.height < 224)
    });
    harness.inject(&[Injected::PointerTo { x: 80.0, y: 120.0 }]);
    client.until("keyboard focus on hovered tile", |recorded| {
        recorded.shell.keyboard_on == Some(left)
    });

    newest.toplevel.destroy();
    newest.xdg.destroy();
    newest.surface.destroy();
    client.until("upper tile fills the column", |recorded| {
        recorded
            .shell
            .last_configure(2)
            .is_some_and(|configure| configure.height == 224)
    });
    assert_eq!(client.received.shell.keyboard_on, Some(left));
}

fn keyed_layer(
    client: &mut Client,
    tag: u32,
    level: Level,
    keys: Keys,
) -> (WlSurface, ZwlrLayerSurfaceV1) {
    let (surface, layer) = client.layer_on(level, tag, Anchor::TOP | Anchor::LEFT, (40, 40), 0);
    layer.set_keyboard_interactivity(keys);
    let pixels = client.pixels(40, 40, tag);
    pixels.fill(0..40, BLUE);
    client.show(&surface, &pixels);
    (surface, layer)
}

#[test]
fn locked_pointer_stays_until_unlocked() {
    let harness = Harness::headless(EXTENT);
    let mut client = harness.client();
    let devices = client.devices();
    let window = mapped(&mut client, 1, (60, 60), GREEN);
    let id = window.surface.id();

    harness.inject(&[Injected::PointerTo { x: 52.0, y: 52.0 }]);
    client.until("pointer focus on window", |recorded| {
        recorded.shell.pointer_on == Some(id)
    });

    let locked = client.lock_pointer(&window.surface, &devices.pointer);
    client.until("pointer locked", |recorded| recorded.input.locked == [true]);

    harness.inject(&[Injected::PointerTo { x: 300.0, y: 220.0 }]);
    client.roundtrip();
    assert_eq!(client.received.shell.pointer_on, Some(id));

    locked.destroy();
    client.roundtrip();
    harness.inject(&[Injected::PointerTo { x: 310.0, y: 230.0 }]);
    client.until("pointer unlocked", |recorded| {
        recorded.shell.pointer_on.is_none()
    });
}

#[test]
fn visible_idle_inhibitor_prevents_idle() {
    let harness = Harness::headless(EXTENT);
    let mut client = harness.client();
    let devices = client.devices();
    let window = mapped(&mut client, 1, (60, 60), GREEN);

    let _notification = client.idle_after(&devices.seat, IDLE_AFTER);
    client.until("session idle", |recorded| recorded.input.idle == [true]);

    let inhibitor = client.inhibit_idle(&window.surface);
    harness.inject(&[Injected::PointerTo { x: 10.0, y: 10.0 }]);
    client.until("session resumed by input", |recorded| {
        recorded.input.idle == [true, false]
    });
    std::thread::sleep(Duration::from_millis(u64::from(IDLE_AFTER) * 6));
    client.roundtrip();
    assert_eq!(client.received.input.idle, [true, false]);

    inhibitor.destroy();
    client.until("session idle after inhibitor removed", |recorded| {
        recorded.input.idle == [true, false, true]
    });
}

const HOLDING: [SerialKind; 2] = [SerialKind::ButtonPressed, SerialKind::ButtonReleased];

#[derive(Default)]
struct Woken(AtomicBool);

impl Wake for Woken {
    fn wake(self: Arc<Self>) {
        self.0.store(true, Ordering::SeqCst);
    }
}

#[test]
fn shared_output_keeps_press_serials() {
    let harness = Harness::headless(EXTENT);
    let mut client = harness.client();
    let _devices = client.devices();
    let _window = mapped(&mut client, 1, (60, 60), GREEN);
    let host = Host::with_reader(client.display()).unwrap();
    let serials = host.serials().unwrap();
    client.roundtrip();
    assert_eq!(serials.latest(&HOLDING), None);
    client.roundtrip();
    assert!(serials.latest(&[SerialKind::KeyboardEntered]).is_some());

    harness.inject(&[
        Injected::PointerTo { x: 52.0, y: 52.0 },
        Injected::Button {
            code: BTN_LEFT,
            pressed: true,
        },
    ]);
    client.until("button press delivered", |recorded| {
        !recorded.shell.pressed.is_empty()
    });
    let pressed = Some(Serial {
        serial: *client.received.shell.pressed.last().unwrap(),
        kind: SerialKind::ButtonPressed,
    });
    assert_eq!(serials.latest(&HOLDING), pressed);

    harness.inject(&[Injected::PointerTo { x: 40.0, y: 30.0 }]);
    client.roundtrip();
    assert_eq!(serials.latest(&HOLDING), pressed);

    let woken = Arc::new(Woken::default());
    serials.register_waker(SerialKind::ButtonReleased, Waker::from(Arc::clone(&woken)));
    harness.inject(&[Injected::Button {
        code: BTN_LEFT,
        pressed: false,
    }]);
    client.roundtrip();
    let released = serials.latest(&HOLDING).unwrap();
    assert_eq!(released.kind, SerialKind::ButtonReleased);
    assert_ne!(Some(released), pressed);
    assert!(woken.0.load(Ordering::SeqCst));

    harness.press(&[A]);
    client.roundtrip();
    let acted = [SerialKind::ButtonPressed, SerialKind::KeyPressed];
    assert_eq!(
        serials.latest(&acted).map(|latest| latest.kind),
        Some(SerialKind::KeyPressed)
    );
}

fn blue_popup() -> CreateWindowAux {
    CreateWindowAux::new()
        .background_pixel(X11_BLUE)
        .override_redirect(1)
        .event_mask(EventMask::BUTTON_PRESS)
}

fn next_x11_press(x11: &RustConnection) -> ButtonPressEvent {
    loop {
        if let Event::ButtonPress(press) = x11.wait_for_event().expect("X11 connection stays open")
        {
            return press;
        }
    }
}

#[test]
fn click_reaches_x11_menu_opened_during_press() {
    let harness = Harness::headless(EXTENT);
    let (x11, screen) = harness.x11();
    let red = CreateWindowAux::new()
        .background_pixel(X11_RED)
        .event_mask(EventMask::BUTTON_PRESS);
    let page = x11_window(&x11, screen, (0, 0), (200, 150), &red);
    harness.frame_where(move |snapshot| shows(snapshot, 100, 100, SHOWN_RED));
    let placed = x11
        .translate_coordinates(page, x11.setup().roots[screen].root, 0, 0)
        .unwrap()
        .reply()
        .unwrap();
    let (x, y) = (f64::from(placed.dst_x), f64::from(placed.dst_y));
    harness.inject(&[
        Injected::PointerTo {
            x: x + 10.0,
            y: y + 10.0,
        },
        Injected::Button {
            code: BTN_LEFT,
            pressed: true,
        },
    ]);
    assert_eq!(next_x11_press(&x11).event, page);

    let menu_at = (placed.dst_x + 40, placed.dst_y + 40);
    let menu = x11_window(&x11, screen, menu_at, (80, 60), &blue_popup());
    let inside = (menu_at.0 + 40, menu_at.1 + 30);
    let shown = (
        u32::from(inside.0.unsigned_abs()),
        u32::from(inside.1.unsigned_abs()),
    );
    harness.frame_where(move |snapshot| shows(snapshot, shown.0, shown.1, SHOWN_BLUE));
    harness.inject(&[Injected::Button {
        code: BTN_LEFT,
        pressed: false,
    }]);
    harness.click(f64::from(inside.0), f64::from(inside.1));

    let press = next_x11_press(&x11);
    assert_eq!(press.event, menu);
    assert_eq!((press.root_x, press.root_y), inside);
}

#[test]
fn screen_keyboard_is_wanted_for_text_fields_in_tablet_mode() {
    let harness = Harness::headless(EXTENT);
    let mut client = harness.client();
    let devices = client.devices();
    let field = mapped(&mut client, 1, (60, 60), GREEN);
    let field_id = field.surface.id();
    client.until("keyboard focus on the field", |recorded| {
        recorded.shell.keyboard_on == Some(field_id)
    });
    let manager: zwp_text_input_manager_v3::ZwpTextInputManagerV3 = client.global(1);
    let text_input = manager.get_text_input(&devices.seat);
    client.roundtrip();

    let (mut announced, wanted): (Announced, bool) =
        Announced::subscribe(screen_keyboard::PROTOCOL.method(screen_keyboard::WANTED));
    assert!(!wanted);
    text_input.enable();
    text_input.commit();
    client.roundtrip();
    harness.inject(&[Injected::TabletMode { on: true }]);
    announced.until(
        screen_keyboard::CAPABILITY,
        screen_keyboard::CHANGED,
        "the keyboard wanted for a field in tablet mode",
        |wanted: &bool| *wanted,
    );

    text_input.disable();
    text_input.commit();
    client.roundtrip();
    announced.until(
        screen_keyboard::CAPABILITY,
        screen_keyboard::CHANGED,
        "the keyboard unwanted once the field lets go",
        |wanted: &bool| !*wanted,
    );

    text_input.enable();
    text_input.commit();
    client.roundtrip();
    announced.until(
        screen_keyboard::CAPABILITY,
        screen_keyboard::CHANGED,
        "the keyboard wanted again",
        |wanted: &bool| *wanted,
    );
    harness.inject(&[Injected::TabletMode { on: false }]);
    announced.until(
        screen_keyboard::CAPABILITY,
        screen_keyboard::CHANGED,
        "the keyboard unwanted out of tablet mode",
        |wanted: &bool| !*wanted,
    );
}
