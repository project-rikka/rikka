use rikka_compositor::{Extent, Injected, Snapshot};
use rikka_settings::seam::protocol;
use rikka_wayland_client::wp_viewporter::WpViewporter;
use rikka_wayland_client::zwlr_layer_surface_v1::Anchor;
use rikka_wayland_client::zxdg_toplevel_decoration_v1::Mode;
use x11rb::connection::Connection as _;
use x11rb::protocol::Event;
use x11rb::protocol::xproto::{
    AtomEnum, ConnectionExt as _, CreateGCAux, CreateWindowAux, EventMask, PropMode, Rectangle,
    WindowClass,
};
use x11rb::rust_connection::RustConnection;
use x11rb::wrapper::ConnectionExt as _;

use crate::common::{BTN_LEFT, Client, Harness, Toplevel, shows};

const EXTENT: Extent = Extent {
    width: 501,
    height: 400,
};

const RED: [u8; 4] = [0, 0, 255, 255];
const GREEN: [u8; 4] = [0, 255, 0, 255];
const SHOWN_RED: [u8; 4] = [255, 0, 0, 255];
const SHOWN_GREEN: [u8; 4] = [0, 255, 0, 255];

const X11_RED: u32 = 0x00ff_0000;
const X11_GREEN: u32 = 0x0000_ff00;

const WINDOW_LEFT_PIXEL: u32 = 60;
const CAPTION_MIDDLE: f64 = 16.0;
const BEYOND_SLOP: f64 = 8.0;
const CAPTION: i32 = 39;
const EDGE: u32 = 1;
const WINDOW_MIDDLE: f64 = 48.0 + 50.0;

fn scaled(scale: f64) -> Harness {
    let displays = format!("rikka-headless-headless-0-scale = {scale}\n");
    Harness::full(EXTENT, &[("rikka.displays", displays.as_str())])
}

fn rescale(harness: &Harness, scale: f64) {
    let _: serde_json::Value = harness.ask(protocol::set(
        "rikka.displays",
        "rikka-headless-headless-0-scale",
        scale,
    ));
}

fn atom(x11: &RustConnection, name: &str) -> u32 {
    let interned = x11.intern_atom(false, name.as_bytes()).unwrap();
    interned.reply().unwrap().atom
}

fn pixels(logical: i32, scale: f64) -> i32 {
    (f64::from(logical) * scale + 0.5).floor() as i32
}

fn below_caption(logical: i32, scale: f64) -> u32 {
    (pixels(CAPTION + logical, scale) - pixels(CAPTION, scale)) as u32
}

fn striped(client: &mut Client, window: &Toplevel, logical: (i32, i32), buffer: (i32, i32)) {
    let viewporter: WpViewporter = client.global(1);
    let viewport = viewporter.get_viewport(&window.surface);
    viewport.set_destination(logical.0, logical.1);
    let canvas = client.pixels(buffer.0, buffer.1, window.tag);
    for row in 0..buffer.1 {
        let colour = if row % 2 == 0 { RED } else { GREEN };
        canvas.fill(row..row + 1, colour);
    }
    client.show(&window.surface, &canvas);
}

fn stripes(snapshot: &Snapshot, x: u32) -> Option<(u32, u32)> {
    let colour = |y: u32| {
        [SHOWN_RED, SHOWN_GREEN]
            .iter()
            .position(|stripe| shows(snapshot, x, y, *stripe))
    };
    let (first, leading) = (0..snapshot.height()).find_map(|y| Some((y, colour(y)?)))?;
    let count = (first..snapshot.height())
        .enumerate()
        .take_while(|(index, y)| colour(*y) == Some((leading + index) % 2))
        .count();
    Some((first, count as u32))
}

#[test]
fn dragged_window_keeps_every_pixel_and_follows_the_pointer_by_single_pixels() {
    for scale in [1.25, 1.5, 1.75] {
        let harness = scaled(scale);
        let mut client = harness.client();
        let _devices = client.devices();
        let window = client.decorated_toplevel(1, Mode::ServerSide);
        client.ack(&window.xdg, 1);
        let logical = (261, 61);
        let buffer = (pixels(logical.0, scale), pixels(logical.1, scale));
        striped(&mut client, &window, logical, buffer);

        let middle = (WINDOW_MIDDLE * scale) as u32;
        let whole = below_caption(logical.1, scale) - EDGE;
        let settled = harness.frame_where(move |snapshot| {
            stripes(snapshot, middle).is_some_and(|(_, count)| count == whole)
        });
        let (start, _) = stripes(&settled, middle).expect("striped window shown");

        let grip = (
            f64::from(middle) / scale,
            f64::from(start) / scale - CAPTION_MIDDLE,
        );
        harness.inject(&[
            Injected::PointerTo {
                x: grip.0,
                y: grip.1,
            },
            Injected::Button {
                code: BTN_LEFT,
                pressed: true,
            },
        ]);
        harness.inject(&[Injected::PointerTo {
            x: grip.0,
            y: grip.1 + BEYOND_SLOP,
        }]);
        for step in 1..=12 {
            harness.inject(&[Injected::PointerTo {
                x: grip.0,
                y: grip.1 + f64::from(step) / scale,
            }]);
            harness.frame_where(move |snapshot| {
                stripes(snapshot, middle) == Some((start + step, whole))
            });
        }
        harness.inject(&[Injected::Button {
            code: BTN_LEFT,
            pressed: false,
        }]);
        harness.frame_where(move |snapshot| stripes(snapshot, middle) == Some((start + 12, whole)));
    }
}

#[test]
fn buffer_a_pixel_off_its_logical_size_is_shown_unstretched() {
    let scale = 1.25;
    for off in [-1, 1] {
        let harness = scaled(scale);
        let mut client = harness.client();
        let window = client.toplevel(1);
        client.ack(&window.xdg, 1);
        let logical = (120, 62);
        let buffer = (pixels(120, scale), pixels(62, scale) + off);
        striped(&mut client, &window, logical, buffer);
        let middle = (WINDOW_MIDDLE * scale) as u32;
        let intact = pixels(62, scale).min(buffer.1) as u32 - 2 * EDGE;
        harness.frame_where(move |snapshot| {
            stripes(snapshot, middle).is_some_and(|(_, count)| count == intact)
        });
    }
}

#[test]
fn surface_filling_an_output_leaves_no_pixel_bare() {
    for scale in [1.1, 1.25, 1.33, 1.5, 1.7, 1.75] {
        let harness = scaled(scale);
        let mut client = harness.client();
        let (surface, _layer) = client.layer(1, Anchor::all(), (0, 0), -1);
        let (_, _, width, height) = client.received.shell.layer_configured[0];
        let viewporter: WpViewporter = client.global(1);
        let viewport = viewporter.get_viewport(&surface);
        viewport.set_destination(width as i32, height as i32);
        let canvas = client.pixels(1, 1, 1);
        canvas.fill(0..1, GREEN);
        client.show(&surface, &canvas);
        let (right, bottom) = (EXTENT.width - 1, EXTENT.height - 1);
        harness.frame_where(move |snapshot| {
            [(0, bottom / 2), (right, bottom / 2), (right / 2, bottom)]
                .iter()
                .all(|(x, y)| shows(snapshot, *x, *y, SHOWN_GREEN))
        });
    }
}

#[test]
fn x11_window_is_drawn_and_pointed_at_in_its_own_pixels() {
    let scale = 1.25;
    let size = (302, 77);
    let harness = scaled(scale);
    let (x11, screen) = harness.x11();
    let screen = &x11.setup().roots[screen];
    let (root, depth) = (screen.root, screen.root_depth);

    let stripe = x11.generate_id().unwrap();
    x11.create_pixmap(depth, stripe, root, 1, 2).unwrap();
    for (row, colour) in [(0, X11_RED), (1, X11_GREEN)] {
        let pen = x11.generate_id().unwrap();
        x11.create_gc(pen, stripe, &CreateGCAux::new().foreground(colour))
            .unwrap();
        let dot = Rectangle {
            x: 0,
            y: row,
            width: 1,
            height: 1,
        };
        x11.poly_fill_rectangle(stripe, pen, &[dot]).unwrap();
    }
    let window = x11.generate_id().unwrap();
    let look = CreateWindowAux::new()
        .background_pixmap(stripe)
        .event_mask(EventMask::BUTTON_PRESS);
    x11.create_window(
        depth,
        window,
        root,
        0,
        0,
        size.0,
        size.1,
        0,
        WindowClass::INPUT_OUTPUT,
        screen.root_visual,
        &look,
    )
    .unwrap();
    x11.map_window(window).unwrap();
    x11.flush().unwrap();

    let middle = (WINDOW_MIDDLE * scale) as u32;
    let whole = below_caption(pixels(i32::from(size.1), 1.0 / scale), scale) - EDGE;
    let shown = harness.frame_where(move |snapshot| {
        stripes(snapshot, middle).is_some_and(|(_, count)| count == whole)
    });
    let (top, _) = stripes(&shown, middle).expect("striped window shown");
    let geometry = x11.get_geometry(window).unwrap().reply().unwrap();
    assert_eq!((geometry.width, geometry.height), size);

    let at = |pixel: u32| (f64::from(pixel) + 0.5) / scale;
    harness.click(at(WINDOW_LEFT_PIXEL + 40), at(top + 10));
    let pressed = loop {
        if let Event::ButtonPress(pressed) = x11.wait_for_event().unwrap() {
            break pressed;
        }
    };
    assert_eq!((pressed.event_x, pressed.event_y), (40, 10));

    let resources = x11
        .get_property(
            false,
            root,
            AtomEnum::RESOURCE_MANAGER,
            AtomEnum::STRING,
            0,
            64,
        )
        .unwrap()
        .reply()
        .unwrap();
    let resources = String::from_utf8(resources.value).unwrap();
    assert!(resources.contains("Xft.dpi:\t120\n"), "{resources}");

    let (rescaled, logical) = (1.5, 62);
    rescale(&harness, rescaled);
    let middle = (WINDOW_MIDDLE * rescaled) as u32;
    let whole = below_caption(logical, rescaled) - EDGE;
    harness.frame_where(move |snapshot| {
        stripes(snapshot, middle).is_some_and(|(_, count)| count == whole)
    });
    let geometry = x11.get_geometry(window).unwrap().reply().unwrap();
    assert_eq!((geometry.width, geometry.height), (363, 93));

    let extents = x11
        .get_property(
            false,
            window,
            atom(&x11, "_NET_FRAME_EXTENTS"),
            AtomEnum::CARDINAL,
            0,
            4,
        )
        .unwrap()
        .reply()
        .unwrap();
    let extents: Vec<u32> = extents.value32().unwrap().collect();
    assert_eq!(extents, [0, 0, pixels(CAPTION, rescaled) as u32, 0]);
}

#[test]
fn maximized_x11_window_still_fills_an_output_that_is_rescaled() {
    let harness = scaled(1.0);
    let (x11, screen) = harness.x11();
    let screen = &x11.setup().roots[screen];
    let window = x11.generate_id().unwrap();
    x11.create_window(
        screen.root_depth,
        window,
        screen.root,
        0,
        0,
        200,
        100,
        0,
        WindowClass::INPUT_OUTPUT,
        screen.root_visual,
        &CreateWindowAux::new()
            .background_pixel(X11_GREEN)
            .event_mask(EventMask::STRUCTURE_NOTIFY),
    )
    .unwrap();
    x11.change_property32(
        PropMode::REPLACE,
        window,
        atom(&x11, "_NET_WM_STATE"),
        AtomEnum::ATOM,
        &[
            atom(&x11, "_NET_WM_STATE_MAXIMIZED_VERT"),
            atom(&x11, "_NET_WM_STATE_MAXIMIZED_HORZ"),
        ],
    )
    .unwrap();
    x11.map_window(window).unwrap();
    x11.flush().unwrap();
    let fills = |width: u16, height: u16, scale: f64| {
        let caption = pixels(CAPTION, scale) as u32;
        u32::from(width).abs_diff(EXTENT.width) <= 1
            && (u32::from(height) + caption).abs_diff(EXTENT.height) <= 1
    };

    for scale in [1.0, 1.5, 1.25, 2.0] {
        if scale != 1.0 {
            rescale(&harness, scale);
        }
        loop {
            if let Event::ConfigureNotify(stands) = x11.wait_for_event().unwrap()
                && fills(stands.width, stands.height, scale)
            {
                break;
            }
        }
        let caption = pixels(CAPTION, scale) as u32;
        harness.frame_where(move |snapshot| {
            let (across, down) = (EXTENT.width / 2, EXTENT.height / 2);
            let (right, bottom) = (EXTENT.width - 3, EXTENT.height - 3);
            [
                (2, down),
                (right, down),
                (across, caption + 2),
                (across, bottom),
            ]
            .iter()
            .all(|(x, y)| shows(snapshot, *x, *y, SHOWN_GREEN))
                && !shows(snapshot, across, caption - 3, SHOWN_GREEN)
        });
        let stands = x11.get_geometry(window).unwrap().reply().unwrap();
        let size = (stands.width, stands.height);
        assert!(fills(size.0, size.1, scale), "{size:?} at {scale}");
    }
}
