use rikka_compositor::Extent;
use rikka_seam::Request;
use rikka_session::toplevels::{CAPABILITY, STATE, State};
use rikka_types::{Rect, RoundedRect, WindowView};
use rikka_wayland::Host;
use rikka_wayland_client::zwlr_layer_surface_v1::Anchor;
use rikka_window_view::WindowViews;

use crate::common::{Harness, shows};

const EXTENT: Extent = Extent {
    width: 320,
    height: 240,
};

const RED: [u8; 4] = [0, 0, 255, 255];
const GREEN: [u8; 4] = [0, 255, 0, 255];
const BLUE: [u8; 4] = [255, 0, 0, 255];
const SHOWN_RED: [u8; 4] = [255, 0, 0, 255];
const SHOWN_GREEN: [u8; 4] = [0, 255, 0, 255];
const SHOWN_BLUE: [u8; 4] = [0, 0, 255, 255];

#[test]
fn window_view_draws_inside_clip() {
    let harness = Harness::full(EXTENT, &[]);
    let mut client = harness.client();
    let window = client.toplevel(1);
    client.ack(&window.xdg, 1);
    let content = client.pixels(40, 30, 1);
    content.fill(0..30, RED);
    client.show(&window.surface, &content);

    let (panel, _layer) = client.layer(2, Anchor::BOTTOM | Anchor::RIGHT, (120, 80), 0);
    let backing = client.pixels(120, 80, 2);
    backing.fill(0..80, BLUE);
    client.show(&panel, &backing);
    harness.frame_where(move |snapshot| shows(snapshot, 270, 200, SHOWN_BLUE));

    let state: State = harness.ask(Request::new(CAPABILITY, STATE));
    let id = state.toplevels[0].id.clone();
    let host = Host::read_by_owner(client.display());
    let views = WindowViews::bind(&host).expect("window view global");
    let mut shown = views.inside(&panel);
    shown.show(&[WindowView::new(id, Rect::new(10.0, 10.0, 80.0, 60.0))
        .clip(RoundedRect::rect(Rect::new(0.0, 0.0, 50.0, 80.0)))]);
    panel.commit();
    client.roundtrip();
    harness.frame_where(move |snapshot| {
        shows(snapshot, 230, 200, SHOWN_RED) && shows(snapshot, 270, 200, SHOWN_BLUE)
    });

    content.fill(0..30, GREEN);
    client.show(&window.surface, &content);
    harness.frame_where(move |snapshot| shows(snapshot, 230, 200, SHOWN_GREEN));

    shown.show(&[]);
    panel.commit();
    client.roundtrip();
    harness.frame_where(move |snapshot| shows(snapshot, 230, 200, SHOWN_BLUE));
}
