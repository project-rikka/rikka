use rikka_compositor::{Extent, Injected};

use crate::common::client::Client;
use crate::common::shell::Devices;
use crate::common::{Harness, Toplevel, mapped};

const EXTENT: Extent = Extent {
    width: 320,
    height: 240,
};

const GREEN: [u8; 4] = [0, 255, 0, 255];

const TAB: u32 = 15;
const ALT: u32 = 56;

struct Desk {
    harness: Harness,
    client: Client,
    windows: Vec<Toplevel>,
    devices: Devices,
}

impl Desk {
    fn of_three() -> Desk {
        let harness = Harness::full(EXTENT, &[]);
        let mut client = harness.client();
        let devices = client.devices();
        let windows: Vec<Toplevel> = (1..=3)
            .map(|tag| mapped(&mut client, tag, (60, 60), GREEN))
            .collect();
        let newest = windows[2].surface.id();
        client.until("keyboard focus on newest window", |recorded| {
            recorded.shell.keyboard_on == Some(newest)
        });
        Desk {
            harness,
            client,
            windows,
            devices,
        }
    }

    fn keys(&self, keys: &[(u32, bool)]) {
        let injected: Vec<Injected> = keys
            .iter()
            .map(|(code, pressed)| Injected::Key {
                code: *code,
                pressed: *pressed,
            })
            .collect();
        self.harness.inject(&injected);
    }

    fn keyboard_on(&mut self, window: usize, what: &str) {
        let surface = self.windows[window].surface.id();
        self.client
            .until(what, |recorded| recorded.shell.keyboard_on == Some(surface));
    }
}

#[test]
fn alt_tab_cycles_in_mru_order() {
    let mut desk = Desk::of_three();

    desk.harness.press(&[ALT, TAB]);
    desk.keyboard_on(1, "Alt+Tab tap switches to previous window");

    desk.harness.press(&[ALT, TAB]);
    desk.keyboard_on(2, "second Alt+Tab tap switches back");

    desk.keys(&[
        (ALT, true),
        (TAB, true),
        (TAB, false),
        (TAB, true),
        (TAB, false),
        (ALT, false),
    ]);
    desk.keyboard_on(0, "two Tabs under one Alt go two windows back");
    assert!(
        !desk.client.received.shell.keys.contains(&TAB),
        "switching Tabs not delivered to windows"
    );
}

#[test]
fn shortcut_inhibiting_window_receives_alt_tab() {
    let mut desk = Desk::of_three();
    let seat = desk.devices.seat.clone();
    let _inhibitor = desk
        .client
        .inhibit_shortcuts(&desk.windows[2].surface, &seat);

    desk.keys(&[(ALT, true), (TAB, true), (TAB, false)]);
    desk.client
        .until("Tab delivered to the inhibiting window", |recorded| {
            recorded.shell.keys.contains(&TAB)
        });
    desk.keys(&[(ALT, false)]);
    desk.keys(&[(TAB, true), (TAB, false)]);
    desk.client.until("later keys still delivered", |recorded| {
        recorded
            .shell
            .keys
            .iter()
            .filter(|key| **key == TAB)
            .count()
            == 2
    });
    assert_eq!(
        desk.client.received.shell.keyboard_on,
        Some(desk.windows[2].surface.id()),
        "inhibiting window keeps the keyboard"
    );
}
