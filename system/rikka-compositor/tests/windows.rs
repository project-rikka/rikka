use rikka_compositor::{Extent, Injected};
use rikka_input::evdev::{KEY_LEFTALT, KEY_LEFTCTRL, KEY_LEFTMETA, KEY_LEFTSHIFT};
use rikka_seam::Request;
use rikka_session::lock::{self, LockState};
use rikka_session::toplevels::{self, ToplevelRef};
use rikka_theme::Theme;
use rikka_wayland_client::rikka_placement_manager_v1;
use rikka_wayland_client::wl_compositor;
use rikka_wayland_client::zwlr_layer_surface_v1::Anchor;
use rikka_wayland_client::zxdg_toplevel_decoration_v1::Mode;
use x11rb::connection::Connection as _;
use x11rb::protocol::Event;
use x11rb::protocol::xproto::{
    AtomEnum, ConfigureWindowAux, ConnectionExt as _, CreateWindowAux, EventMask, WindowClass,
};

use crate::common::input::{J, LEFT, RIGHT, UP};
use crate::common::shortcuts::Announced;
use crate::common::{BTN_LEFT, Client, Harness, Toplevel, mapped, shows, tile};

const EXTENT: Extent = Extent {
    width: 320,
    height: 240,
};

const TILING: [(&str, &str); 1] = [("rikka.windows", "layout = \"tiling\"\n")];

const GREEN: [u8; 4] = [0, 255, 0, 255];
const BLUE: [u8; 4] = [255, 0, 0, 255];
const RED: [u8; 4] = [0, 0, 255, 255];
const SHOWN_GREEN: [u8; 4] = [0, 255, 0, 255];
const SHOWN_BLUE: [u8; 4] = [0, 0, 255, 255];
const SHOWN_RED: [u8; 4] = [255, 0, 0, 255];
const X11_RED: u32 = 0x00ff_0000;

const MAXIMIZED: u32 = 1;
const ACTIVATED: u32 = 4;
const TILED_LEFT: u32 = 5;

#[test]
fn small_fullscreen_window_is_centred_on_black() {
    const FULLSCREEN: u32 = 2;
    const BLACK: [u8; 4] = [0, 0, 0, 255];
    for says_it_is_opaque in [true, false] {
        let harness = Harness::headless(EXTENT);
        let mut client = harness.client();
        let _beneath = mapped(&mut client, 9, (320, 240), RED);
        harness.frame_where(move |snapshot| shows(snapshot, 60, 60, SHOWN_RED));
        let window = mapped(&mut client, 1, (40, 30), GREEN);
        window.toplevel.set_fullscreen(None);
        client.until("window configured as fullscreen", |recorded| {
            recorded
                .shell
                .last_configure(1)
                .is_some_and(|configure| configure.states.contains(&FULLSCREEN))
        });
        client.ack(&window.xdg, 1);
        let pixels = client.pixels(200, 240, 2);
        pixels.fill(0..240, GREEN);
        if says_it_is_opaque {
            let compositor: wl_compositor::WlCompositor = client.global(4);
            let opaque = compositor.create_region();
            opaque.add(0, 0, 200, 240);
            window.surface.set_opaque_region(Some(&opaque));
        }
        client.show(&window.surface, &pixels);

        harness.frame_where(move |snapshot| {
            shows(snapshot, 10, 120, BLACK)
                && shows(snapshot, 70, 120, SHOWN_GREEN)
                && shows(snapshot, 250, 120, SHOWN_GREEN)
                && shows(snapshot, 310, 120, BLACK)
        });
    }
}

#[test]
fn toplevel_is_configured_mapped_and_focused() {
    let harness = Harness::headless(EXTENT);
    let mut client = harness.client();
    let _devices = client.devices();
    let window = mapped(&mut client, 1, (40, 30), GREEN);

    let first = client.received.shell.configured[0].clone();
    assert_eq!(
        (first.width, first.height),
        (0, 0),
        "floating window chooses its size"
    );
    harness.frame_where(move |snapshot| shows(snapshot, 60, 60, SHOWN_GREEN));
    let id = window.surface.id();
    client.until("keyboard focus on new window", |recorded| {
        recorded.shell.keyboard_on == Some(id)
    });
    client.until("window configured as activated", |recorded| {
        recorded
            .shell
            .last_configure(1)
            .is_some_and(|configure| configure.states.contains(&ACTIVATED))
    });
}

#[test]
fn grabbing_popup_dismissed_by_outside_click() {
    let harness = Harness::headless(EXTENT);
    let mut client = harness.client();
    let devices = client.devices();
    let window = mapped(&mut client, 1, (100, 80), GREEN);

    harness.click(60.0, 60.0);
    client.until("click delivered", |recorded| {
        !recorded.shell.pressed.is_empty()
    });
    let serial = *client.received.shell.pressed.last().unwrap();
    let popup = client.popup(&window, 7, (10, 10), (30, 20));
    popup.popup.grab(&devices.seat, serial);
    popup.surface.commit();
    client.until("popup configured", |recorded| {
        recorded.shell.serial(7).is_some() && !recorded.shell.popup_placed.is_empty()
    });
    client.ack(&popup.xdg, 7);
    let pixels = client.pixels(30, 20, 70);
    pixels.fill(0..20, BLUE);
    client.show(&popup.surface, &pixels);
    harness.frame_where(move |snapshot| shows(snapshot, 80, 72, SHOWN_BLUE));

    harness.click(300.0, 220.0);
    client.until("popup dismissed", |recorded| {
        recorded.shell.popup_done.contains(&7)
    });
}

#[test]
fn toplevels_seam_maximizes_and_restores_window() {
    let harness = Harness::full(EXTENT, &[]);
    let mut client = harness.client();
    let _window = mapped(&mut client, 1, (40, 30), GREEN);
    let listed: toplevels::State =
        harness.ask(Request::new(toplevels::CAPABILITY, toplevels::STATE));
    let id = listed.toplevels[0].id.clone();
    assert!(!listed.toplevels[0].maximized);

    let _: () = harness.ask(
        Request::new(toplevels::CAPABILITY, toplevels::MAXIMIZE).encode(&ToplevelRef::new(&id)),
    );
    client.until("window configured maximized", |recorded| {
        recorded
            .shell
            .last_configure(1)
            .is_some_and(|configure| configure.states.contains(&MAXIMIZED))
    });
    let listed: toplevels::State =
        harness.ask(Request::new(toplevels::CAPABILITY, toplevels::STATE));
    assert!(listed.toplevels[0].maximized);

    let _: () = harness.ask(
        Request::new(toplevels::CAPABILITY, toplevels::UNMAXIMIZE).encode(&ToplevelRef::new(&id)),
    );
    client.until("window configured restored", |recorded| {
        recorded
            .shell
            .last_configure(1)
            .is_some_and(|configure| !configure.states.contains(&MAXIMIZED))
    });
    let listed: toplevels::State =
        harness.ask(Request::new(toplevels::CAPABILITY, toplevels::STATE));
    assert!(!listed.toplevels[0].maximized);
}

#[test]
fn maximized_window_rounds_only_behind_a_translucent_frame() {
    const BORDER: i32 = 10;
    const CORNER: u32 = BORDER as u32 + 1;
    for (background, rounds) in [("solid", false), ("glass", true), ("liquid", true)] {
        let settings = format!("background = \"{background}\"\n");
        let harness = Harness::full(EXTENT, &[("rikka.appearance", &settings)]);
        let mut client = harness.client();
        let sides = [
            (Anchor::TOP | Anchor::LEFT | Anchor::RIGHT, (0, 10)),
            (Anchor::BOTTOM | Anchor::LEFT | Anchor::RIGHT, (0, 10)),
            (Anchor::LEFT | Anchor::TOP | Anchor::BOTTOM, (10, 0)),
            (Anchor::RIGHT | Anchor::TOP | Anchor::BOTTOM, (10, 0)),
        ];
        let _frame: Vec<_> = (10..)
            .zip(sides)
            .map(|(tag, (anchor, size))| {
                let band = client.layer(tag, anchor, size, BORDER);
                let clear = client.pixels(BORDER, BORDER, tag);
                clear.fill(0..BORDER, [0; 4]);
                client.show(&band.0, &clear);
                band
            })
            .collect();

        let window = client.toplevel(1);
        window.toplevel.set_maximized();
        let inside = (
            EXTENT.width as i32 - BORDER * 2,
            EXTENT.height as i32 - BORDER * 2,
        );
        client.until("window configured inside the frame", |recorded| {
            recorded.shell.last_configure(1).is_some_and(|configure| {
                configure.states.contains(&MAXIMIZED)
                    && (configure.width, configure.height) == inside
            })
        });
        client.ack(&window.xdg, 1);
        let pixels = client.pixels(inside.0, inside.1, 1);
        pixels.fill(0..inside.1, GREEN);
        client.show(&window.surface, &pixels);
        harness.frame_where(move |snapshot| {
            shows(snapshot, 160, 120, SHOWN_GREEN)
                && shows(snapshot, CORNER, 120, SHOWN_GREEN)
                && shows(snapshot, CORNER, CORNER, SHOWN_GREEN) != rounds
        });
    }
}

#[test]
fn modal_dialog_holds_focus_over_its_parent() {
    let harness = Harness::headless(EXTENT);
    let mut client = harness.client();
    let _devices = client.devices();
    let parent = mapped(&mut client, 1, (200, 160), GREEN);
    let dialog = client.dialog(2, &parent, true);
    client.ack(&dialog.xdg, 2);
    let pixels = client.pixels(60, 40, 2);
    pixels.fill(0..40, BLUE);
    client.show(&dialog.surface, &pixels);
    let dialog = dialog.surface.id();
    client.until("modal dialog focused", |recorded| {
        recorded.shell.keyboard_on == Some(dialog)
    });
    harness.frame_where(move |snapshot| {
        shows(snapshot, 124, 128, SHOWN_BLUE) && shows(snapshot, 172, 128, SHOWN_BLUE)
    });

    let before = client.received.shell.pressed.len();
    harness.click(60.0, 60.0);
    harness.click(148.0, 128.0);
    client.until("only the dialog hears presses", |recorded| {
        recorded.shell.pointer_on == Some(dialog) && recorded.shell.pressed.len() == before + 1
    });
    client.roundtrip();
    assert_eq!(client.received.shell.pressed.len(), before + 1);
    assert_eq!(client.received.shell.keyboard_on, Some(dialog));
    harness.frame_where(move |snapshot| shows(snapshot, 148, 128, SHOWN_BLUE));
}

#[test]
fn windows_arrive_within_the_screen_when_they_fit() {
    let harness = Harness::headless(EXTENT);
    let mut client = harness.client();
    let _devices = client.devices();
    let _large = mapped(&mut client, 1, (300, 230), GREEN);
    harness.frame_where(|snapshot| {
        shows(snapshot, 160, 12, SHOWN_GREEN)
            && shows(snapshot, 317, 120, SHOWN_GREEN)
            && !shows(snapshot, 18, 100, SHOWN_GREEN)
    });
}

#[test]
fn palettes_stand_where_their_program_puts_them() {
    let harness = Harness::headless(EXTENT);
    let mut client = harness.client();
    let _devices = client.devices();
    let placements: rikka_placement_manager_v1::RikkaPlacementManagerV1 = client.global(1);
    let parent = client.decorated_toplevel(1, Mode::ServerSide);
    let _followed = placements.get_placement(&parent.toplevel).with_key(1u32);
    client.ack(&parent.xdg, 1);
    let pixels = client.pixels(200, 120, 1);
    pixels.fill(0..120, GREEN);
    client.show(&parent.surface, &pixels);

    let palette = client.dialog(2, &parent, false);
    let placement = placements.get_placement(&palette.toplevel).with_key(2u32);
    placement.set_position(1, 150, 60);
    client.ack(&palette.xdg, 2);
    let pixels = client.pixels(40, 30, 2);
    pixels.fill(0..30, BLUE);
    client.show(&palette.surface, &pixels);
    harness.frame_where(|snapshot| {
        shows(snapshot, 48 + 155, 48 + 65, SHOWN_BLUE)
            && shows(snapshot, 48 + 145, 48 + 75, SHOWN_GREEN)
    });
    client.roundtrip();
    assert_eq!(client.received.shell.moves, []);

    placement.set_position(2, 20, 80);
    client.roundtrip();
    harness.frame_where(|snapshot| shows(snapshot, 48 + 25, 48 + 85, SHOWN_BLUE));

    placement.set_position(3, 1000, 80);
    client.until("palette kept on the screen", |recorded| {
        recorded.shell.moves == [(2, 3, 320 - 40 - 48 - 1000, 0)]
    });

    let button = |pressed| Injected::Button {
        code: BTN_LEFT,
        pressed,
    };
    harness.inject(&[
        Injected::PointerTo { x: 90.0, y: 60.0 },
        button(true),
        Injected::PointerTo { x: 80.0, y: 60.0 },
        Injected::PointerTo { x: 70.0, y: 80.0 },
        button(false),
    ]);
    client.until(
        "program told that the person moved its window",
        |recorded| recorded.shell.moves.last() == Some(&(1, 0, -20, 20)),
    );
    assert_eq!(client.received.shell.moves.len(), 2);
}

#[test]
fn palettes_shown_before_their_window_go_to_it_when_it_comes() {
    let harness = Harness::headless(EXTENT);
    let mut client = harness.client();
    let _devices = client.devices();
    let palette = mapped(&mut client, 1, (40, 30), BLUE);
    let window = client.toplevel(2);
    palette.toplevel.set_parent(Some(&window.toplevel));
    let placements: rikka_placement_manager_v1::RikkaPlacementManagerV1 = client.global(1);
    let placement = placements.get_placement(&palette.toplevel).with_key(1u32);
    placement.set_position(1, 100, 50);
    client.ack(&window.xdg, 2);
    let pixels = client.pixels(180, 120, 2);
    pixels.fill(0..120, GREEN);
    client.show(&window.surface, &pixels);
    harness.frame_where(|snapshot| {
        let (x, y) = (80, 80);
        shows(snapshot, x + 105, y + 55, SHOWN_BLUE) && shows(snapshot, x + 50, y + 55, SHOWN_GREEN)
    });
    client.roundtrip();
    assert_eq!(client.received.shell.moves, []);
}

#[test]
fn locked_session_shows_only_lock_surface() {
    let harness = Harness::headless(EXTENT);
    let mut client = harness.client();
    let _devices = client.devices();
    let output = client.output();
    mapped(&mut client, 1, (60, 60), GREEN);
    harness.frame_where(move |snapshot| shows(snapshot, 60, 60, SHOWN_GREEN));

    let lock = client.lock();
    let surface = client.surface();
    let _guard = lock.get_lock_surface(&surface, &output);
    client.until("lock surface configured", |recorded| {
        !recorded.shell.lock_configured.is_empty()
    });
    let (_, width, height) = client.received.shell.lock_configured[0];
    assert_eq!((width, height), (320, 240));
    let pixels = client.pixels(320, 240, 40);
    pixels.fill(0..240, BLUE);
    client.show(&surface, &pixels);
    client.until("session locked", |recorded| recorded.shell.locked);
    let locked = harness.frame_where(move |snapshot| shows(snapshot, 60, 60, SHOWN_BLUE));
    assert!(shows(&locked, 300, 220, SHOWN_BLUE));
    client.until("keyboard focus on lock surface", |recorded| {
        recorded.shell.keyboard_on == Some(surface.id())
    });

    lock.unlock_and_destroy();
    client.roundtrip();
    harness.frame_where(move |snapshot| shows(snapshot, 60, 60, SHOWN_GREEN));
}

#[test]
fn session_stays_locked_after_locker_exits() {
    let harness = Harness::headless(EXTENT);
    let mut desk = harness.client();
    let output = desk.output();
    let _window = mapped(&mut desk, 1, (60, 60), GREEN);
    harness.frame_where(move |snapshot| shows(snapshot, 60, 60, SHOWN_GREEN));
    assert_eq!(lock_state(&harness), LockState::Open);

    {
        let mut locker = harness.client();
        let output = locker.output();
        let lock = locker.lock();
        let surface = locker.surface();
        let _guard = lock.get_lock_surface(&surface, &output);
        locker.until("lock surface configured", |recorded| {
            !recorded.shell.lock_configured.is_empty()
        });
        let pixels = locker.pixels(320, 240, 50);
        pixels.fill(0..240, BLUE);
        locker.show(&surface, &pixels);
        locker.until("session locked", |recorded| recorded.shell.locked);
        assert_eq!(lock_state(&harness), LockState::Locked);
    }

    until_lock_state(LockState::Abandoned, "locker exit detected");
    let abandoned = harness.frame_where(move |snapshot| !shows(snapshot, 300, 220, SHOWN_BLUE));
    assert!(!shows(&abandoned, 60, 60, SHOWN_GREEN));

    let lock = desk.lock();
    let surface = desk.surface();
    let _guard = lock.get_lock_surface(&surface, &output);
    desk.until("new lock surface configured", |recorded| {
        !recorded.shell.lock_configured.is_empty()
    });
    let pixels = desk.pixels(320, 240, 51);
    pixels.fill(0..240, RED);
    desk.show(&surface, &pixels);
    desk.until("session locked again", |recorded| recorded.shell.locked);
    assert_eq!(lock_state(&harness), LockState::Locked);
    harness.frame_where(move |snapshot| shows(snapshot, 60, 60, SHOWN_RED));

    lock.unlock_and_destroy();
    desk.roundtrip();
    harness.frame_where(move |snapshot| shows(snapshot, 60, 60, SHOWN_GREEN));
    assert_eq!(lock_state(&harness), LockState::Open);
}

#[test]
fn locked_start_shows_nothing_until_unlock() {
    let harness = Harness::starting_locked(EXTENT, &[]);
    assert_eq!(lock_state(&harness), LockState::Sealed);
    let mut desk = harness.client();
    let output = desk.output();
    let _window = mapped(&mut desk, 1, (60, 60), GREEN);
    desk.roundtrip();
    let sealed = harness.frame_where(move |_| true);
    assert!(!shows(&sealed, 60, 60, SHOWN_GREEN));

    {
        let mut early = harness.client();
        let output = early.output();
        let lock = early.lock();
        let surface = early.surface();
        let _guard = lock.get_lock_surface(&surface, &output);
        early.until("early lock surface configured", |recorded| {
            !recorded.shell.lock_configured.is_empty()
        });
    }
    until_lock_state(LockState::Abandoned, "early locker exit detected");
    let left = harness.frame_where(move |_| true);
    assert!(!shows(&left, 60, 60, SHOWN_GREEN));

    let lock = desk.lock();
    let surface = desk.surface();
    let _guard = lock.get_lock_surface(&surface, &output);
    desk.until("lock surface configured", |recorded| {
        !recorded.shell.lock_configured.is_empty()
    });
    let pixels = desk.pixels(320, 240, 52);
    pixels.fill(0..240, RED);
    desk.show(&surface, &pixels);
    desk.until("session locked", |recorded| recorded.shell.locked);
    assert_eq!(lock_state(&harness), LockState::Locked);
    harness.frame_where(move |snapshot| shows(snapshot, 60, 60, SHOWN_RED));

    lock.unlock_and_destroy();
    desk.roundtrip();
    harness.frame_where(move |snapshot| shows(snapshot, 60, 60, SHOWN_GREEN));
    assert_eq!(lock_state(&harness), LockState::Open);
}

fn lock_state(harness: &Harness) -> LockState {
    harness.ask(lock::PROTOCOL.method(lock::STATE))
}

fn until_lock_state(expected: LockState, what: &str) {
    let (mut announced, state): (Announced, LockState) =
        Announced::subscribe(lock::PROTOCOL.method(lock::STATE));
    if state == expected {
        return;
    }
    announced.until(
        lock::CAPABILITY,
        lock::CHANGED,
        what,
        |state: &LockState| *state == expected,
    );
}

#[test]
fn two_windows_tile_side_by_side() {
    let harness = Harness::full(EXTENT, &TILING);
    let mut client = harness.client();
    let _first = tile(&mut client, 1, GREEN);
    let alone = client.received.shell.last_configure(1).cloned().unwrap();
    assert_eq!((alone.width, alone.height), (304, 224));

    let _second = tile(&mut client, 2, BLUE);
    client.until("first window configured to make room", |recorded| {
        recorded.shell.last_configure(1).is_some_and(|configure| {
            (configure.width, configure.height) == (148, 224)
                && configure.states.contains(&TILED_LEFT)
        })
    });
    let second = client.received.shell.last_configure(2).cloned().unwrap();
    assert_eq!((second.width, second.height), (148, 224));
    harness.frame_where(move |snapshot| shows(snapshot, 200, 100, SHOWN_BLUE));
}

#[test]
fn focused_tile_is_outlined_in_the_selection_colour() {
    let harness = Harness::full(EXTENT, &TILING);
    let mut client = harness.client();
    let first = tile(&mut client, 1, GREEN);
    let _second = tile(&mut client, 2, BLUE);
    client.until("first window configured to make room", |recorded| {
        recorded
            .shell
            .last_configure(1)
            .is_some_and(|configure| (configure.width, configure.height) == (148, 224))
    });
    client.ack(&first.xdg, 1);
    let pixels = client.pixels(148, 224, 1);
    pixels.fill(0..224, GREEN);
    client.show(&first.surface, &pixels);

    let selection = Theme::default().palette().selection.to_rgba8();
    harness.frame_where(move |snapshot| {
        shows(snapshot, 163, 100, selection)
            && shows(snapshot, 312, 100, selection)
            && shows(snapshot, 200, 7, selection)
            && !shows(snapshot, 157, 100, selection)
            && shows(snapshot, 200, 100, SHOWN_BLUE)
    });

    harness.click(60.0, 100.0);
    harness.frame_where(move |snapshot| {
        shows(snapshot, 157, 100, selection)
            && shows(snapshot, 7, 100, selection)
            && !shows(snapshot, 163, 100, selection)
            && shows(snapshot, 120, 60, SHOWN_GREEN)
    });
}

#[test]
fn tiles_have_rounded_corners_and_an_edge() {
    let harness = Harness::full(EXTENT, &TILING);
    let mut client = harness.client();
    let first = tile(&mut client, 1, GREEN);
    let _second = tile(&mut client, 2, BLUE);
    client.until("first window configured to make room", |recorded| {
        recorded
            .shell
            .last_configure(1)
            .is_some_and(|configure| (configure.width, configure.height) == (148, 224))
    });
    client.ack(&first.xdg, 1);
    let pixels = client.pixels(148, 224, 1);
    pixels.fill(0..224, GREEN);
    client.show(&first.surface, &pixels);

    harness.frame_where(move |snapshot| {
        shows(snapshot, 140, 24, SHOWN_GREEN)
            && !shows(snapshot, 154, 9, SHOWN_GREEN)
            && shows(snapshot, 180, 24, SHOWN_BLUE)
            && !shows(snapshot, 165, 9, SHOWN_BLUE)
            && shows(snapshot, 166, 100, SHOWN_BLUE)
            && !shows(snapshot, 164, 100, SHOWN_BLUE)
    });
}

fn side_by_side(harness: &Harness, client: &mut Client) -> (Toplevel, Toplevel) {
    let first = tile(client, 1, GREEN);
    let second = tile(client, 2, BLUE);
    client.until("first window configured to make room", |recorded| {
        recorded
            .shell
            .last_configure(1)
            .is_some_and(|configure| (configure.width, configure.height) == (148, 224))
    });
    client.ack(&first.xdg, 1);
    let pixels = client.pixels(148, 224, 1);
    pixels.fill(0..224, GREEN);
    client.show(&first.surface, &pixels);
    harness.frame_where(|snapshot| {
        shows(snapshot, 60, 100, SHOWN_GREEN) && shows(snapshot, 240, 100, SHOWN_BLUE)
    });
    (first, second)
}

fn configured(client: &Client, tag: u32) -> Option<(i32, i32)> {
    client
        .received
        .shell
        .last_configure(tag)
        .map(|configure| (configure.width, configure.height))
}

#[test]
fn keyboard_focus_crosses_tiles_and_brings_the_pointer() {
    let harness = Harness::full(EXTENT, &TILING);
    let mut client = harness.client();
    let _devices = client.devices();
    let (first, second) = side_by_side(&harness, &mut client);
    let (first, second) = (first.surface.id(), second.surface.id());
    client.until("newest tile focused", |recorded| {
        recorded.shell.keyboard_on == Some(second)
    });

    harness.press(&[KEY_LEFTMETA, LEFT]);
    client.until("left tile focused with the pointer on it", |recorded| {
        recorded.shell.keyboard_on == Some(first) && recorded.shell.pointer_on == Some(first)
    });

    harness.press(&[KEY_LEFTMETA, RIGHT]);
    client.until("right tile focused with the pointer on it", |recorded| {
        recorded.shell.keyboard_on == Some(second) && recorded.shell.pointer_on == Some(second)
    });
}

#[test]
fn keyboard_move_swaps_the_focused_tile_with_its_neighbour() {
    let harness = Harness::full(EXTENT, &TILING);
    let mut client = harness.client();
    let _tiles = side_by_side(&harness, &mut client);

    harness.press(&[KEY_LEFTMETA, KEY_LEFTCTRL, LEFT]);
    harness.frame_where(|snapshot| {
        shows(snapshot, 60, 100, SHOWN_BLUE) && shows(snapshot, 240, 100, SHOWN_GREEN)
    });
}

#[test]
fn toggled_split_stacks_the_tiles() {
    let harness = Harness::full(EXTENT, &TILING);
    let mut client = harness.client();
    let _tiles = side_by_side(&harness, &mut client);

    harness.press(&[KEY_LEFTMETA, J]);
    client.until("tiles stacked one above the other", |recorded| {
        [1, 2].into_iter().all(|tag| {
            recorded
                .shell
                .last_configure(tag)
                .is_some_and(|configure| (configure.width, configure.height) == (304, 108))
        })
    });
}

#[test]
fn preselected_side_receives_the_next_window() {
    let harness = Harness::full(EXTENT, &TILING);
    let mut client = harness.client();
    let _tiles = side_by_side(&harness, &mut client);

    harness.press(&[KEY_LEFTMETA, KEY_LEFTALT, UP]);
    harness.frame_where(|snapshot| {
        !shows(snapshot, 240, 60, SHOWN_BLUE) && shows(snapshot, 240, 180, SHOWN_BLUE)
    });
    let _third = tile(&mut client, 3, RED);
    assert_eq!(configured(&client, 3), Some((148, 108)));
    client.until("preselected tile halved", |recorded| {
        recorded
            .shell
            .last_configure(2)
            .is_some_and(|configure| (configure.width, configure.height) == (148, 108))
    });
    harness.frame_where(|snapshot| shows(snapshot, 240, 60, SHOWN_RED));
}

#[test]
fn held_resize_keeps_widening_the_focused_tile() {
    let harness = Harness::full(EXTENT, &TILING);
    let mut client = harness.client();
    let _tiles = side_by_side(&harness, &mut client);
    let chord = [KEY_LEFTMETA, KEY_LEFTSHIFT, RIGHT];

    harness.press(&chord);
    client.until("right tile widened one step", |recorded| {
        recorded
            .shell
            .last_configure(2)
            .is_some_and(|configure| configure.width == 164)
    });
    assert_eq!(configured(&client, 1).map(|(width, _)| width), Some(132));

    harness.hold(&chord);
    client.until("held chord repeats", |recorded| {
        recorded
            .shell
            .last_configure(2)
            .is_some_and(|configure| configure.width >= 196)
    });
    harness.release(&chord);
}

#[test]
fn x11_window_is_mapped_and_drawn() {
    let harness = Harness::headless(EXTENT);
    let (x11, screen) = harness.x11();
    let root = x11.setup().roots[screen].root;
    let depth = x11.setup().roots[screen].root_depth;
    let visual = x11.setup().roots[screen].root_visual;
    let window = x11.generate_id().unwrap();
    x11.create_window(
        depth,
        window,
        root,
        0,
        0,
        60,
        40,
        0,
        WindowClass::INPUT_OUTPUT,
        visual,
        &CreateWindowAux::new().background_pixel(X11_RED),
    )
    .unwrap();
    x11.map_window(window).unwrap();
    x11.flush().unwrap();

    let fill = Theme::default().palette().background.to_rgba8();
    harness.frame_where(move |snapshot| {
        shows(snapshot, 70, 100, SHOWN_RED)
            && shows(snapshot, 70, 50, fill)
            && !shows(snapshot, 70, 70, SHOWN_RED)
    });
    let extents = x11
        .intern_atom(false, b"_NET_FRAME_EXTENTS")
        .unwrap()
        .reply()
        .unwrap()
        .atom;
    let published = x11
        .get_property(false, window, extents, AtomEnum::CARDINAL, 0, 4)
        .unwrap()
        .reply()
        .unwrap();
    assert_eq!(
        published.value32().map(Iterator::collect::<Vec<u32>>),
        Some(vec![0, 0, 39, 0])
    );
    let geometry = x11.get_geometry(window).unwrap().reply().unwrap();
    assert_eq!((geometry.width, geometry.height), (60, 40));
}

#[test]
fn floating_x11_window_moves_itself() {
    let harness = Harness::headless(EXTENT);
    let (x11, screen) = harness.x11();
    let root = x11.setup().roots[screen].root;
    let depth = x11.setup().roots[screen].root_depth;
    let visual = x11.setup().roots[screen].root_visual;
    let window = x11.generate_id().unwrap();
    x11.create_window(
        depth,
        window,
        root,
        0,
        0,
        60,
        40,
        0,
        WindowClass::INPUT_OUTPUT,
        visual,
        &CreateWindowAux::new().background_pixel(X11_RED),
    )
    .unwrap();
    x11.map_window(window).unwrap();
    x11.flush().unwrap();
    harness.frame_where(move |snapshot| shows(snapshot, 70, 100, SHOWN_RED));

    x11.configure_window(window, &ConfigureWindowAux::new().x(200).y(150))
        .unwrap();
    x11.flush().unwrap();

    harness.frame_where(move |snapshot| {
        shows(snapshot, 230, 170, SHOWN_RED) && !shows(snapshot, 70, 100, SHOWN_RED)
    });
}

#[test]
fn held_pointer_follows_an_x11_window_that_moves_itself() {
    let harness = Harness::headless(EXTENT);
    let (x11, screen) = harness.x11();
    let root = x11.setup().roots[screen].root;
    let depth = x11.setup().roots[screen].root_depth;
    let visual = x11.setup().roots[screen].root_visual;
    let window = x11.generate_id().unwrap();
    x11.create_window(
        depth,
        window,
        root,
        0,
        0,
        60,
        40,
        0,
        WindowClass::INPUT_OUTPUT,
        visual,
        &CreateWindowAux::new()
            .background_pixel(X11_RED)
            .event_mask(EventMask::BUTTON_PRESS | EventMask::BUTTON_MOTION),
    )
    .unwrap();
    x11.map_window(window).unwrap();
    x11.flush().unwrap();
    harness.frame_where(move |snapshot| shows(snapshot, 70, 100, SHOWN_RED));

    harness.inject(&[
        Injected::PointerTo { x: 70.0, y: 100.0 },
        Injected::Button {
            code: BTN_LEFT,
            pressed: true,
        },
    ]);
    while !matches!(x11.wait_for_event().unwrap(), Event::ButtonPress(_)) {}
    x11.configure_window(window, &ConfigureWindowAux::new().x(200).y(150))
        .unwrap();
    x11.flush().unwrap();
    harness.frame_where(move |snapshot| shows(snapshot, 230, 170, SHOWN_RED));

    harness.inject(&[Injected::PointerTo { x: 75.0, y: 104.0 }]);
    let moved = loop {
        if let Event::MotionNotify(motion) = x11.wait_for_event().unwrap()
            && (motion.root_x, motion.root_y) != (70, 100)
        {
            break motion;
        }
    };
    assert_eq!((moved.root_x, moved.root_y), (75, 104));
}
