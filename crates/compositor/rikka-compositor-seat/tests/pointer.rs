use std::time::Duration;

use rikka_compositor_types::{Gesture, Press};

use crate::common::{Server, State};
use rikka_compositor_geometry::Point;
use rikka_compositor_seat::{
    Button, CursorImage, CursorShape, Focus, GrabFocus, Motion, PointerGrab, PointerHandle,
    RelativeMotion, SeatEvent,
};
use rikka_wayland_client::wl_compositor::WlCompositor;
use rikka_wayland_client::wl_pointer;
use rikka_wayland_client::wp_pointer_warp_v1::WpPointerWarpV1;
use rikka_wayland_client::zwp_pointer_gestures_v1::ZwpPointerGesturesV1;
use rikka_wayland_client::zwp_relative_pointer_manager_v1::ZwpRelativePointerManagerV1;
use rikka_wayland_client::{
    wp_cursor_shape_device_v1, wp_cursor_shape_manager_v1, zwp_pointer_gesture_pinch_v1,
    zwp_pointer_gesture_swipe_v1, zwp_relative_pointer_v1,
};

const LEFT: u32 = 0x110;

fn entered(received: &crate::common::Received) -> Vec<(u32, u32)> {
    received
        .pointer
        .iter()
        .filter_map(|event| match event {
            wl_pointer::Event::Enter {
                serial, surface, ..
            } => Some((*serial, surface.id())),
            _ => None,
        })
        .collect()
}

fn left(received: &crate::common::Received) -> Vec<u32> {
    received
        .pointer
        .iter()
        .filter_map(|event| match event {
            wl_pointer::Event::Leave { surface, .. } => Some(surface.id()),
            _ => None,
        })
        .collect()
}

fn motion_to(state: &mut State, id: Option<(u32, (f64, f64))>, at: (f64, f64)) {
    let under =
        id.map(|(id, origin)| Focus::new(state.surface(id), Point::new(origin.0, origin.1)));
    state.seat_mut().motion(Motion {
        location: Point::new(at.0, at.1),
        under,
        time: Duration::from_millis(3),
    });
    state.seat_mut().frame();
}

fn click(state: &mut State, press: Press) -> u32 {
    let serial = state.seat_mut().button(Button {
        code: LEFT,
        press,
        time: Duration::from_millis(4),
    });
    state.seat_mut().frame();
    serial
}

#[test]
fn implicit_grab_keeps_focus() {
    let server = Server::start();
    let mut client = server.connect();
    let seat = client.seat(0);
    let _pointer = seat.get_pointer();
    let first = client.mapped(50, 50);
    let second = client.mapped(50, 50);
    let (a, b) = (first.id, second.id);

    server.call(move |state| {
        motion_to(state, Some((a, (0.0, 0.0))), (10.0, 10.0));
        click(state, Press::Pressed);
        motion_to(state, Some((b, (100.0, 0.0))), (110.0, 10.0));
    });
    client.roundtrip();
    assert_eq!(
        entered(&client.received)
            .iter()
            .map(|(_, id)| *id)
            .collect::<Vec<_>>(),
        vec![a]
    );
    assert!(client.received.pointer.iter().any(|event| matches!(
        event,
        wl_pointer::Event::Motion { surface_x, .. } if *surface_x == 110.0
    )));

    server.call(move |state| {
        click(state, Press::Released);
    });
    client.roundtrip();
    assert_eq!(left(&client.received), vec![a]);
    assert_eq!(
        entered(&client.received)
            .iter()
            .map(|(_, id)| *id)
            .collect::<Vec<_>>(),
        vec![a, b]
    );
    assert!(
        client
            .received
            .pointer
            .iter()
            .any(|event| matches!(event, wl_pointer::Event::Frame))
    );
}

#[test]
fn focus_changes_outside_input_end_their_frame() {
    type Change = fn(&mut State, u32);
    let cases: [(&str, Change); 3] = [
        ("warp onto a surface", |state, id| {
            let under = Some(Focus::new(state.surface(id), Point::new(0.0, 0.0)));
            state.seat_mut().warp(Motion {
                location: Point::new(5.0, 5.0),
                under,
                time: Duration::from_millis(3),
            });
        }),
        ("grab clearing focus", |state, id| {
            motion_to(state, Some((id, (0.0, 0.0))), (5.0, 5.0));
            state
                .seat_mut()
                .set_pointer_grab(Successor, GrabFocus::Clear);
        }),
        ("grab ending", |state, id| {
            motion_to(state, Some((id, (0.0, 0.0))), (5.0, 5.0));
            state
                .seat_mut()
                .set_pointer_grab(Successor, GrabFocus::Clear);
            state.seat_mut().end_pointer_grab();
        }),
    ];
    for (name, change) in cases {
        let server = Server::start();
        let mut client = server.connect();
        let seat = client.seat(0);
        let _pointer = seat.get_pointer();
        let id = client.mapped(50, 50).id;
        server.call(move |state| change(state, id));
        client.roundtrip();
        assert!(
            matches!(
                client.received.pointer.last(),
                Some(wl_pointer::Event::Frame)
            ),
            "{name}: {:?}",
            client.received.pointer
        );
    }
}

#[test]
fn client_hears_every_pointer_movement_in_its_own_units() {
    let server = Server::start();
    let mut client = server.connect();
    let pointer = client.seat(0).get_pointer();
    let gestures: ZwpPointerGesturesV1 = client.global(1);
    let _swipe = gestures.get_swipe_gesture(&pointer);
    let _pinch = gestures.get_pinch_gesture(&pointer);
    let relatives: ZwpRelativePointerManagerV1 = client.global(1);
    let _relative = relatives.get_relative_pointer(&pointer);
    let id = client.mapped(50, 50).id;

    server.call(move |state| {
        for client in state.display.clients().iter() {
            client.set_units(1.5);
        }
        let time = Duration::from_millis(5);
        let delta = Point::new(4.0, -2.0);
        motion_to(state, Some((id, (0.0, 0.0))), (2.0, 2.0));
        motion_to(state, Some((id, (0.0, 0.0))), (4.0, 8.0));
        let mut seat = state.seat_mut();
        seat.relative_motion(RelativeMotion {
            delta,
            unaccelerated: delta,
            time,
        });
        seat.gesture(Gesture::SwipeBegin { fingers: 3, time });
        seat.gesture(Gesture::SwipeUpdate { delta, time });
        seat.gesture(Gesture::SwipeEnd {
            cancelled: false,
            time,
        });
        seat.gesture(Gesture::PinchBegin { fingers: 2, time });
        seat.gesture(Gesture::PinchUpdate {
            delta,
            scale: 2.0,
            rotation: 0.0,
            time,
        });
    });
    client.roundtrip();

    let received = &client.received;
    assert!(received.pointer.iter().any(|event| matches!(
        event,
        wl_pointer::Event::Motion { surface_x, surface_y, .. }
            if (*surface_x, *surface_y) == (6.0, 12.0)
    )));
    assert!(received.relative.iter().any(|event| matches!(
        event,
        zwp_relative_pointer_v1::Event::RelativeMotion { dx, dy, .. }
            if (*dx, *dy) == (6.0, -3.0)
    )));
    assert!(received.swipe.iter().any(|event| matches!(
        event,
        zwp_pointer_gesture_swipe_v1::Event::Update { dx, dy, .. }
            if (*dx, *dy) == (6.0, -3.0)
    )));
    assert!(received.pinch.iter().any(|event| matches!(
        event,
        zwp_pointer_gesture_pinch_v1::Event::Update { dx, dy, scale, .. }
            if (*dx, *dy, *scale) == (6.0, -3.0, 2.0)
    )));
}

#[test]
fn client_names_points_in_its_own_units() {
    let server = Server::start();
    let mut client = server.connect();
    let pointer = client.seat(0).get_pointer();
    let warps: WpPointerWarpV1 = client.global(1);
    let target = client.mapped(50, 50);
    let id = target.id;
    server.call(move |state| {
        for client in state.display.clients().iter() {
            client.set_units(1.5);
        }
        motion_to(state, Some((id, (10.0, 0.0))), (12.0, 2.0));
    });
    client.roundtrip();
    let (serial, _) = entered(&client.received)[0];

    let image = client.global::<WlCompositor>(6).create_surface();
    pointer.set_cursor(serial, Some(&image), 8, 11);
    warps.warp_pointer(&target.surface, &pointer, 6.0, 3.0, serial);
    client.roundtrip();
    let (hotspots, warped) = server.call(|state| {
        let hotspots: Vec<(f64, f64)> = state
            .events
            .iter()
            .filter_map(|event| match event {
                SeatEvent::Cursor {
                    image: CursorImage::Surface { hotspot, .. },
                    ..
                } => Some((hotspot.x * 1.5, hotspot.y * 1.5)),
                _ => None,
            })
            .collect();
        let warped: Vec<(f64, f64)> = state
            .events
            .iter()
            .filter_map(|event| match event {
                SeatEvent::Warp { location, .. } => Some((*location).into()),
                _ => None,
            })
            .collect();
        (hotspots, warped)
    });
    assert_eq!(hotspots, [(8.0, 11.0)]);
    assert_eq!(warped, [(14.0, 2.0)]);
}

#[test]
fn stale_serial_rejects_cursor() {
    let server = Server::start();
    let mut client = server.connect();
    let seat = client.seat(0);
    let pointer = seat.get_pointer();
    let target = client.mapped(50, 50);
    let id = target.id;
    server.call(move |state| motion_to(state, Some((id, (0.0, 0.0))), (5.0, 5.0)));
    client.roundtrip();
    let (serial, _) = entered(&client.received)[0];

    let manager: wp_cursor_shape_manager_v1::WpCursorShapeManagerV1 = client.global(2);
    let device = manager.get_pointer(&pointer);
    device.set_shape(
        serial.wrapping_sub(1),
        wp_cursor_shape_device_v1::Shape::Wait,
    );
    device.set_shape(serial, wp_cursor_shape_device_v1::Shape::Grabbing);
    client.roundtrip();
    let shapes: Vec<CursorImage> = server.call(|state| {
        state
            .events
            .iter()
            .filter_map(|event| match event {
                SeatEvent::Cursor { image, .. } => Some(*image),
                _ => None,
            })
            .collect()
    });
    assert_eq!(
        shapes.last(),
        Some(&CursorImage::Shape(CursorShape::Grabbing))
    );
    assert!(!shapes.contains(&CursorImage::Shape(CursorShape::Wait)));
    assert_eq!(CursorShape::Grabbing.name(), "grabbing");
}

#[test]
fn scroll_sends_source_value120_and_stop() {
    let server = Server::start();
    let mut client = server.connect();
    let seat = client.seat(0);
    let _pointer = seat.get_pointer();
    let target = client.mapped(50, 50);
    let id = target.id;
    server.call(move |state| {
        motion_to(state, Some((id, (0.0, 0.0))), (5.0, 5.0));
        let mut axis = rikka_compositor_seat::Axis::new(Duration::from_millis(9));
        axis.source = Some(rikka_compositor_types::AxisSource::Wheel);
        axis.vertical = rikka_compositor_seat::AxisMotion {
            value: 15.0,
            v120: Some(120),
            stopped: false,
            inverted: true,
        };
        axis.horizontal.stopped = true;
        state.seat_mut().axis(axis);
        state.seat_mut().frame();
    });
    client.roundtrip();
    let tail: Vec<&wl_pointer::Event> = client
        .received
        .pointer
        .iter()
        .skip_while(|event| !matches!(event, wl_pointer::Event::AxisSource { .. }))
        .collect();
    assert!(matches!(tail[0], wl_pointer::Event::AxisSource { .. }));
    assert!(matches!(tail[1], wl_pointer::Event::AxisStop { .. }));
    assert!(matches!(
        tail[2],
        wl_pointer::Event::AxisRelativeDirection { .. }
    ));
    assert!(matches!(
        tail[3],
        wl_pointer::Event::AxisValue120 { value120: 120, .. }
    ));
    assert!(matches!(tail[4], wl_pointer::Event::Axis { value, .. } if *value == 15.0));
    assert!(matches!(tail[5], wl_pointer::Event::Frame));
}

#[derive(Debug)]
struct Successor;

impl PointerGrab<State> for Successor {
    fn motion(&mut self, pointer: &mut PointerHandle<'_, State>, motion: &Motion) {
        pointer
            .state()
            .note(format!("successor saw {:?}", motion.location));
    }

    fn ended(&mut self, state: &mut State) {
        state.note("successor ended");
    }
}
