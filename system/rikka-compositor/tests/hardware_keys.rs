use rikka_compositor::Extent;
use rikka_seam::Request;
use rikka_session::shortcuts::{self, Activation, Shortcut};

use crate::common::client::Client;
use crate::common::shell::Devices;
use crate::common::shortcuts::Announced;
use crate::common::{Harness, Toplevel, mapped};

const EXTENT: Extent = Extent {
    width: 320,
    height: 240,
};

const GREEN: [u8; 4] = [0, 255, 0, 255];

const MUTE: u32 = 113;
const VOLUME_UP: u32 = 115;
const A: u32 = 30;

fn claim(claimed: &[Shortcut]) -> Request {
    shortcuts::PROTOCOL.request_with(shortcuts::CLAIM, claimed)
}

struct Focused {
    client: Client,
    window: Toplevel,
    devices: Devices,
}

fn focused(harness: &Harness) -> Focused {
    let mut client = harness.client();
    let devices = client.devices();
    let window = mapped(&mut client, 1, (60, 60), GREEN);
    let surface = window.surface.id();
    client.until("keyboard focus on the window", |recorded| {
        recorded.shell.keyboard_on == Some(surface)
    });
    Focused {
        client,
        window,
        devices,
    }
}

fn announced(announced: &mut Announced, shortcut: Shortcut) -> Activation {
    announced.until(
        shortcuts::CAPABILITY,
        shortcuts::ACTIVATED,
        "claimed hardware key announced",
        |activation: &Activation| activation.shortcut == shortcut,
    )
}

#[test]
fn volume_key_reaches_window_until_claimed() {
    let harness = Harness::full(EXTENT, &[]);
    let Focused { mut client, .. } = focused(&harness);

    harness.press(&[VOLUME_UP]);
    client.until("unclaimed volume key delivered to the window", |recorded| {
        recorded.shell.keys.contains(&VOLUME_UP)
    });

    let (mut watching, ()) = Announced::subscribe(claim(&[Shortcut::RaiseVolume]));
    harness.press(&[VOLUME_UP]);
    let activation = announced(&mut watching, Shortcut::RaiseVolume);
    assert!(
        activation.output.is_some(),
        "announcement names the pointed output"
    );

    harness.press(&[A]);
    client.until("later key delivered", |recorded| {
        recorded.shell.keys.contains(&A)
    });
    let volume_keys = client
        .received
        .shell
        .keys
        .iter()
        .filter(|key| **key == VOLUME_UP)
        .count();
    assert_eq!(
        volume_keys, 1,
        "claimed volume key withheld from the window"
    );
}

#[test]
fn claimed_key_passes_shortcut_inhibitor() {
    let harness = Harness::full(EXTENT, &[]);
    let Focused {
        mut client,
        window,
        devices,
    } = focused(&harness);
    let _inhibitor = client.inhibit_shortcuts(&window.surface, &devices.seat);

    let (mut watching, ()) = Announced::subscribe(claim(&[Shortcut::ToggleMute]));
    harness.press(&[MUTE]);
    announced(&mut watching, Shortcut::ToggleMute);
}

#[test]
fn claimed_key_works_while_locked() {
    let harness = Harness::full_starting_locked(EXTENT);
    let (mut watching, ()) = Announced::subscribe(claim(&[Shortcut::ToggleMute]));
    harness.press(&[MUTE]);
    announced(&mut watching, Shortcut::ToggleMute);
}
