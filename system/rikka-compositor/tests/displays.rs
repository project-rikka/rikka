use rikka_compositor::{Extent, Injected};
use rikka_input::evdev::{BTN_RIGHT, KEY_LEFTMETA};
use rikka_seam::Request;
use rikka_session::toplevels::{self, Bounds, State, ToplevelRef};
use rikka_session::workspaces::{self, Show};
use rikka_settings::Value;
use rikka_settings::seam::protocol;
use rikka_settings::session::displays::{DOMAIN, ENABLED, POSITION, key};
use rikka_wayland_client::wl_output::WlOutput;
use serde::de::IgnoredAny;
use x11rb::connection::Connection as _;
use x11rb::protocol::xproto::{ConfigureWindowAux, ConnectionExt as _, EventMask};

use crate::common::shortcuts::Announced;
use crate::common::x11::red_window;
use crate::common::{BTN_LEFT, Client, Harness, Toplevel, mapped};

const LEFT: Extent = Extent {
    width: 320,
    height: 240,
};
const RIGHT: Extent = Extent {
    width: 400,
    height: 300,
};

const ON_LEFT: &str = "headless-0";
const ON_RIGHT: &str = "headless-1";
const RIGHT_KEY: &str = "rikka-headless-headless-1";
const FAR_RIGHT_KEY: &str = "rikka-headless-headless-2";

const GREEN: [u8; 4] = [0, 255, 0, 255];

const MAXIMIZED: u32 = 1;
const FULLSCREEN: u32 = 2;

struct Desk {
    harness: Harness,
    announced: Announced,
}

impl Desk {
    fn new() -> Self {
        Self::with(&[LEFT, RIGHT])
    }

    fn with(displays: &[Extent]) -> Self {
        let harness = Harness::displays(displays);
        let (announced, _): (Announced, State) =
            Announced::subscribe(Request::new(toplevels::CAPABILITY, toplevels::STATE));
        Self { harness, announced }
    }

    fn until(
        &mut self,
        what: &str,
        accept: impl Fn(&toplevels::Toplevel) -> bool,
    ) -> toplevels::Toplevel {
        self.announced
            .until(
                toplevels::CAPABILITY,
                toplevels::CHANGED,
                what,
                |state: &State| state.toplevels.first().is_some_and(&accept),
            )
            .toplevels
            .remove(0)
    }

    fn open(&mut self, client: &mut Client, size: (i32, i32)) -> Toplevel {
        let window = mapped(client, 1, size, GREEN);
        self.until("window opened on the left", |listed| {
            listed.output == ON_LEFT && listed.bounds == bounds((48, 48), size)
        });
        window
    }

    fn carry(&self, from: (f64, f64), to: (f64, f64)) {
        self.drag(BTN_LEFT, from, to);
    }

    fn drag(&self, code: u32, from: (f64, f64), to: (f64, f64)) {
        let button = |pressed| Injected::Button { code, pressed };
        self.harness.hold(&[KEY_LEFTMETA]);
        self.harness.inject(&[
            Injected::PointerTo {
                x: from.0,
                y: from.1,
            },
            button(true),
            Injected::PointerTo { x: to.0, y: to.1 },
            button(false),
        ]);
        self.harness.release(&[KEY_LEFTMETA]);
    }

    fn request(&self, method: &str, id: &str) {
        let _: () = self
            .harness
            .ask(Request::new(toplevels::CAPABILITY, method).encode(&ToplevelRef::new(id)));
    }

    fn set(&self, display: &str, suffix: &str, value: impl Into<Value>) {
        self.harness
            .ask::<IgnoredAny>(protocol::set(DOMAIN, &key(display, suffix), value));
    }
}

fn bounds((x, y): (i32, i32), (width, height): (i32, i32)) -> Bounds {
    Bounds {
        x,
        y,
        width,
        height,
    }
}

fn fill(client: &mut Client, window: &Toplevel, state: u32, extent: Extent) {
    let size = (extent.width as i32, extent.height as i32);
    client.until("window configured to fill the display", |recorded| {
        recorded
            .shell
            .last_configure(window.tag)
            .is_some_and(|configure| {
                configure.states.contains(&state) && (configure.width, configure.height) == size
            })
    });
    client.ack(&window.xdg, window.tag);
    let pixels = client.pixels(size.0, size.1, window.tag);
    pixels.fill(0..size.1, GREEN);
    client.show(&window.surface, &pixels);
}

#[test]
fn window_dragged_to_another_display_maximizes_there() {
    let mut desk = Desk::new();
    let mut client = desk.harness.client();
    let window = desk.open(&mut client, (100, 80));

    desk.carry((100.0, 90.0), (420.0, 120.0));
    let dropped = desk.until("window listed on the right", |listed| {
        listed.output == ON_RIGHT && listed.bounds == bounds((368, 78), (100, 80))
    });

    desk.request(toplevels::MAXIMIZE, &dropped.id);
    fill(&mut client, &window, MAXIMIZED, RIGHT);
    desk.until("window fills the right", |listed| {
        listed.output == ON_RIGHT && listed.bounds == bounds((320, 0), (400, 300))
    });

    desk.request(toplevels::UNMAXIMIZE, &dropped.id);
    desk.until("window back where it was dropped", |listed| {
        listed.output == ON_RIGHT && (listed.bounds.x, listed.bounds.y) == (368, 78)
    });
}

#[test]
fn window_dropped_on_a_top_edge_fills_the_display_under_the_pointer() {
    let mut desk = Desk::new();
    let mut client = desk.harness.client();
    let window = desk.open(&mut client, (260, 80));

    desk.carry((290.0, 90.0), (372.0, 0.0));
    fill(&mut client, &window, MAXIMIZED, RIGHT);
    desk.until("window fills the right", |listed| {
        listed.output == ON_RIGHT && listed.bounds == bounds((320, 0), (400, 300))
    });
}

fn right_output(client: &Client) -> WlOutput {
    let right = client
        .globals()
        .into_iter()
        .filter(|global| &*global.interface == "wl_output")
        .nth(1)
        .expect("two displays advertised");
    client.bind(right.name, 4)
}

#[test]
fn window_goes_fullscreen_on_the_display_it_names() {
    let mut desk = Desk::new();
    let mut client = desk.harness.client();
    let window = desk.open(&mut client, (100, 80));

    window.toplevel.set_fullscreen(Some(&right_output(&client)));
    fill(&mut client, &window, FULLSCREEN, RIGHT);
    desk.until("window fills the right", |listed| {
        listed.output == ON_RIGHT && listed.bounds == bounds((320, 0), (400, 300))
    });

    window.toplevel.unset_fullscreen();
    client.roundtrip();
    desk.until("window back on the left", |listed| {
        listed.output == ON_LEFT && (listed.bounds.x, listed.bounds.y) == (48, 48)
    });
}

#[test]
fn window_restored_out_of_sight_stays_on_its_display() {
    let mut desk = Desk::new();
    let mut client = desk.harness.client();
    let window = desk.open(&mut client, (100, 80));
    window.toplevel.set_fullscreen(Some(&right_output(&client)));
    fill(&mut client, &window, FULLSCREEN, RIGHT);
    desk.until("window fills the right", |listed| {
        listed.output == ON_RIGHT && listed.bounds == bounds((320, 0), (400, 300))
    });

    let elsewhere = Show {
        output: Some(ON_RIGHT.to_owned()),
        number: 2,
    };
    let _: () = desk
        .harness
        .ask(Request::new(workspaces::CAPABILITY, workspaces::SHOW).encode(&elsewhere));
    desk.until("window out of sight", |listed| !listed.on_screen);

    window.toplevel.unset_fullscreen();
    client.roundtrip();
    desk.until("window restored within the right", |listed| {
        listed.output == ON_RIGHT && (listed.bounds.x, listed.bounds.y) == (320, 48)
    });
}

#[test]
fn x11_window_resized_mostly_onto_another_display_belongs_there() {
    let mut desk = Desk::new();
    let (x11, screen) = desk.harness.x11();
    let _window = red_window(&x11, screen, EventMask::NO_EVENT);
    desk.until("window opened on the left", |listed| {
        listed.output == ON_LEFT && listed.bounds.x == 48 && listed.bounds.width == 60
    });

    desk.drag(BTN_RIGHT, (100.0, 120.0), (600.0, 120.0));
    desk.until("wide window listed on the right", |listed| {
        listed.output == ON_RIGHT && listed.bounds.x == 48 && listed.bounds.width == 560
    });
}

#[test]
fn x11_window_that_moves_itself_changes_display() {
    let mut desk = Desk::new();
    let (x11, screen) = desk.harness.x11();
    let window = red_window(&x11, screen, EventMask::NO_EVENT);
    x11.configure_window(window, &ConfigureWindowAux::new().x(400).y(100))
        .unwrap();
    x11.flush().unwrap();
    desk.until("window listed on the right", |listed| {
        listed.output == ON_RIGHT && listed.bounds.x == 400
    });
}

#[test]
fn floating_window_follows_its_display() {
    let mut desk = Desk::new();
    let mut client = desk.harness.client();
    let _window = desk.open(&mut client, (100, 80));
    desk.carry((100.0, 90.0), (420.0, 120.0));
    desk.until("window listed on the right", |listed| {
        listed.output == ON_RIGHT
    });

    desk.set(RIGHT_KEY, ENABLED, false);
    desk.until("window brought to the remaining display", |listed| {
        listed.output == ON_LEFT && listed.bounds == bounds((48, 78), (100, 80))
    });

    desk.set(RIGHT_KEY, ENABLED, true);
    desk.set(RIGHT_KEY, POSITION, "-400,0");
    desk.until("window shifted with its display", |listed| {
        listed.output == ON_LEFT && listed.bounds == bounds((448, 78), (100, 80))
    });
}

#[test]
fn maximized_window_of_a_lost_display_fills_the_remaining_one() {
    let mut desk = Desk::new();
    let mut client = desk.harness.client();
    let window = desk.open(&mut client, (100, 80));
    desk.carry((100.0, 90.0), (420.0, 120.0));
    let dropped = desk.until("window listed on the right", |listed| {
        listed.output == ON_RIGHT
    });
    desk.request(toplevels::MAXIMIZE, &dropped.id);
    fill(&mut client, &window, MAXIMIZED, RIGHT);

    desk.set(RIGHT_KEY, ENABLED, false);
    fill(&mut client, &window, MAXIMIZED, LEFT);
    desk.until("window fills the left", |listed| {
        listed.output == ON_LEFT && listed.bounds == bounds((0, 0), (320, 240))
    });

    desk.request(toplevels::UNMAXIMIZE, &dropped.id);
    desk.until("window restored within the left", |listed| {
        !listed.maximized && (listed.bounds.x, listed.bounds.y) == (48, 78)
    });
}

#[test]
fn maximized_window_restores_on_its_moved_display() {
    let mut desk = Desk::new();
    let mut client = desk.harness.client();
    let window = desk.open(&mut client, (100, 80));
    desk.carry((100.0, 90.0), (420.0, 120.0));
    let dropped = desk.until("window listed on the right", |listed| {
        listed.output == ON_RIGHT
    });
    desk.request(toplevels::MAXIMIZE, &dropped.id);
    fill(&mut client, &window, MAXIMIZED, RIGHT);

    desk.set(RIGHT_KEY, POSITION, "-400,0");
    desk.until("window moved with its display", |listed| {
        listed.output == ON_RIGHT && listed.bounds == bounds((0, 0), (400, 300))
    });

    desk.request(toplevels::UNMAXIMIZE, &dropped.id);
    desk.until("window restored on its display", |listed| {
        listed.output == ON_RIGHT && (listed.bounds.x, listed.bounds.y) == (48, 78)
    });
}

#[test]
fn maximized_window_stays_while_another_display_is_lost() {
    let mut desk = Desk::with(&[LEFT, RIGHT, RIGHT]);
    let mut client = desk.harness.client();
    let window = desk.open(&mut client, (100, 80));
    window.toplevel.set_maximized();
    fill(&mut client, &window, MAXIMIZED, LEFT);

    desk.set(RIGHT_KEY, POSITION, "-400,0");
    desk.set(FAR_RIGHT_KEY, POSITION, "320,0");
    desk.until("window moved with its display", |listed| {
        listed.output == ON_LEFT && listed.bounds == bounds((400, 0), (320, 240))
    });

    desk.set(RIGHT_KEY, ENABLED, false);
    desk.until("window still fills its display", |listed| {
        listed.output == ON_LEFT && listed.bounds == bounds((0, 0), (320, 240))
    });
}
