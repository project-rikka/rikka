use std::sync::{Arc, Weak};

use rikka_gamepad::{Event, Gamepads, Identity, Pad, Rumble};
use rikka_nt_abi::NtStatus;
use rikka_nt_hid::{Descriptor, REPORT_DESCRIPTOR, report};
use rikka_nt_shared::{Descriptor as SharedFile, Mutex, OnceLock};
use rustix::event::{EventfdFlags, eventfd};
use rustix::io::Errno;

use super::machine::{CONTROLLER, Description, HID, interface};
use super::property::{Value, key};
use super::tree::{Behind, Device, Interface, ROOT};
use crate::files::refused;
use crate::session::Session;

pub(crate) const VENDOR: u16 = 0x045e;
pub(crate) const PRODUCT: u16 = 0x028e;
pub(crate) const VERSION: u16 = 0x0114;
pub(crate) const MAKER: &str = "Microsoft";
pub(crate) const NAME: &str = "Controller (XBOX 360 For Windows)";

pub(crate) fn preparsed() -> &'static [u8] {
    static BYTES: std::sync::OnceLock<Vec<u8>> = std::sync::OnceLock::new();
    BYTES.get_or_init(|| Descriptor::read(&REPORT_DESCRIPTOR).preparsed())
}

pub(crate) trait Follower: Send + Sync {
    fn moved(&self, gamepad: &Gamepad, pad: &Pad);
    fn left(&self);
}

#[derive(Debug, Default)]
struct State {
    pad: Pad,
    stamp: u32,
    is_gone: bool,
}

pub(crate) struct Gamepad {
    number: u32,
    identity: Identity,
    state: Mutex<State>,
    followers: Mutex<Vec<Weak<dyn Follower>>>,
}

impl std::fmt::Debug for Gamepad {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter
            .debug_struct("Gamepad")
            .field("number", &self.number)
            .field("identity", &self.identity)
            .finish_non_exhaustive()
    }
}

impl Gamepad {
    pub(crate) fn number(&self) -> u32 {
        self.number
    }

    pub(crate) fn state(&self) -> Result<(Pad, u32), NtStatus> {
        let state = self.state.lock();
        if state.is_gone {
            return Err(NtStatus::DEVICE_NOT_CONNECTED);
        }
        Ok((state.pad, state.stamp))
    }

    pub(crate) fn follow(&self, follower: Weak<dyn Follower>) {
        let mut followers = self.followers.lock();
        followers.retain(|known| known.strong_count() > 0);
        followers.push(follower);
    }

    fn for_followers(&self, tell: impl Fn(&dyn Follower)) {
        let followers: Vec<_> = {
            let followers = self.followers.lock();
            followers.iter().filter_map(Weak::upgrade).collect()
        };
        for follower in followers {
            tell(&*follower);
        }
    }

    fn change(&self, pad: Pad) {
        {
            let mut state = self.state.lock();
            state.pad = pad;
            state.stamp = state.stamp.wrapping_add(1);
        }
        self.for_followers(|follower| follower.moved(self, &pad));
        if let Some(subsystem) = &Session::current().subsystem {
            subsystem.gamepad_reported(self.number, &report(&pad));
        }
    }

    fn leave(&self) {
        self.state.lock().is_gone = true;
        self.for_followers(|follower| follower.left());
    }

    pub(crate) fn rumble(&self, strong: u16, weak: u16) -> Result<(), NtStatus> {
        Session::current().hardware.motors.turn(Rumble {
            number: self.number,
            strong,
            weak,
        })
    }

    fn kinds() -> [String; 2] {
        let kind = format!("VID_{VENDOR:04X}&PID_{PRODUCT:04X}");
        [format!("USB\\{kind}"), format!("HID\\{kind}&IG_00")]
    }

    pub(crate) fn ids(&self) -> [String; 2] {
        const FIRST: u32 = 0x0a5e_1000;
        let [bus, hid] = Self::kinds();
        let place = FIRST + self.number;
        [
            format!("{bus}\\{place:08X}"),
            format!("{hid}\\8&{place:08X}&0&0000"),
        ]
    }

    fn devices(self: &Arc<Self>) -> [Device; 2] {
        let [bus, hid] = Self::kinds();
        let [bus_id, hid_id] = self.ids();
        let mut controller = Description {
            id: bus_id,
            parent: ROOT.to_owned(),
            class: CONTROLLER,
            name: "Xbox 360 Controller for Windows".to_owned(),
            maker: MAKER.to_owned(),
            service: "xusb22",
            hardware_ids: vec![format!("{bus}&REV_{VERSION:04X}"), bus.clone()],
        }
        .device(vec![Interface::leading_to(
            interface::CONTROLLER,
            Behind::Controller(self.clone()),
        )]);
        let mut reports = Description {
            id: hid_id,
            parent: controller.id.clone(),
            class: HID,
            name: "HID-compliant game controller".to_owned(),
            maker: "(Standard system devices)".to_owned(),
            service: "",
            hardware_ids: vec![
                hid,
                "HID_DEVICE_SYSTEM_GAME".to_owned(),
                "HID_DEVICE_UP:0001_U:0005".to_owned(),
                "HID_DEVICE".to_owned(),
            ],
        }
        .device(vec![Interface::leading_to(
            interface::HID,
            Behind::Reports(self.clone()),
        )]);
        for device in [&mut controller, &mut reports] {
            let mut container = rikka_nt_abi::Guid::new("5f3a1000-0a5e-4b1d-9c3e-000000000000").0;
            container[12..].copy_from_slice(&self.number.to_be_bytes());
            let container = Value::Id(rikka_nt_abi::Guid(container));
            device.properties.set(key::BASE_CONTAINER, container);
            let name = Value::text(&self.identity.name);
            device.properties.set(key::NAME_BY_BUS, name);
        }
        [controller, reports]
    }
}

#[derive(Debug, Default)]
pub(super) struct Motors {
    orders: Mutex<Vec<Rumble>>,
    wake: OnceLock<SharedFile>,
}

impl Motors {
    fn turn(&self, rumble: Rumble) -> Result<(), NtStatus> {
        const ONE: [u8; 8] = 1u64.to_ne_bytes();
        {
            let mut orders = self.orders.lock();
            orders.retain(|order| order.number != rumble.number);
            orders.push(rumble);
        }
        let wake = self.wake.get().ok_or(NtStatus::DEVICE_NOT_CONNECTED)?;
        match rustix::io::write(wake, &ONE) {
            Ok(_) | Err(Errno::AGAIN) => Ok(()),
            Err(error) => Err(refused(error)),
        }
    }
}

fn open_gamepads() -> std::io::Result<Gamepads> {
    let motors = &Session::current().hardware.motors;
    let wake = eventfd(0, EventfdFlags::NONBLOCK | EventfdFlags::CLOEXEC)?;
    let _ = motors.wake.set(SharedFile::new(wake));
    Gamepads::new()
}

pub(super) fn follow() -> u32 {
    let hardware = &Session::current().hardware;
    let followed = open_gamepads().and_then(|gamepads| {
        let motors = &hardware.motors;
        let wake = motors.wake.get().ok_or(std::io::ErrorKind::NotFound)?;
        let mut known: Vec<Arc<Gamepad>> = Vec::new();
        let orders = || {
            let _ = rustix::io::read(wake, &mut [0; 8]);
            Some(std::mem::take(&mut *motors.orders.lock()))
        };
        gamepads.run(wake.get()?, orders, |event| match event {
            Event::Arrived(number, identity, pad) => {
                tracing::info!(name = identity.name, "gamepad arrived");
                let gamepad = Arc::new(Gamepad {
                    number,
                    identity,
                    state: Mutex::new(State {
                        pad,
                        ..State::default()
                    }),
                    followers: Mutex::default(),
                });
                hardware.arrive(&gamepad.devices());
                known.push(gamepad);
            }
            Event::Changed(number, pad) => {
                if let Some(gamepad) = known.iter().find(|known| known.number == number) {
                    gamepad.change(pad);
                }
            }
            Event::Left(number) => {
                let place = known.iter().position(|known| known.number == number);
                if let Some(gamepad) = place.map(|place| known.swap_remove(place)) {
                    gamepad.leave();
                    hardware.leave(&gamepad.ids());
                }
            }
            Event::Settled => hardware.settle(),
        })
    });
    match followed {
        Ok(()) => 0,
        Err(error) => {
            tracing::warn!("no gamepads: {error}");
            hardware.settle();
            NtStatus::UNSUCCESSFUL.0
        }
    }
}
