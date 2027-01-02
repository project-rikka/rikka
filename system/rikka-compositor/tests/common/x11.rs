use x11rb::connection::Connection as _;
use x11rb::protocol::xproto::{
    ConnectionExt as _, CreateWindowAux, EventMask, Window, WindowClass,
};
use x11rb::rust_connection::RustConnection;

pub(crate) const X11_RED: u32 = 0x00ff_0000;

pub(crate) fn x11_window(
    x11: &RustConnection,
    screen: usize,
    at: (i16, i16),
    size: (u16, u16),
    attributes: &CreateWindowAux,
) -> Window {
    let screen = &x11.setup().roots[screen];
    let window = x11.generate_id().unwrap();
    x11.create_window(
        screen.root_depth,
        window,
        screen.root,
        at.0,
        at.1,
        size.0,
        size.1,
        0,
        WindowClass::INPUT_OUTPUT,
        screen.root_visual,
        attributes,
    )
    .unwrap();
    x11.map_window(window).unwrap();
    x11.flush().unwrap();
    window
}

pub(crate) fn red_window(x11: &RustConnection, screen: usize, events: EventMask) -> Window {
    let attributes = CreateWindowAux::new()
        .background_pixel(X11_RED)
        .event_mask(events);
    x11_window(x11, screen, (0, 0), (60, 40), &attributes)
}
