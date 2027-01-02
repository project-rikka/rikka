mod board;
mod card;
mod gamepads;
mod machine;
mod network;
mod property;
mod storage;
mod tree;

use std::sync::Weak;
use std::time::Duration;

use rikka_nt_abi::NtStatus;
use rikka_nt_shared::{Condvar, Mutex, MutexGuard};

pub(crate) use board::{Processor, fact};
pub use card::Card;
pub(crate) use gamepads::{Follower, Gamepad, MAKER, NAME, PRODUCT, VENDOR, VERSION, preparsed};
pub(crate) use machine::interface;
pub(crate) use property::{Properties, PropertyChange, PropertyKey, Value, key, kind};
pub(crate) use tree::{Behind, Device, Interface, Object, ObjectKind, ROOT, Stage, Tree, problem};

use crate::registry::Registry;
use crate::session::{Session, run_part};
use gamepads::Motors;

const LIMIT: Duration = Duration::from_secs(5);

#[derive(Debug)]
pub(crate) enum Change<'a> {
    Arrived(&'a [Device]),
    Left(&'a [Device]),
}

impl Change<'_> {
    pub(crate) fn devices(&self) -> &[Device] {
        match self {
            Self::Arrived(devices) | Self::Left(devices) => devices,
        }
    }

    pub(crate) fn is_arrival(&self) -> bool {
        matches!(self, Self::Arrived(_))
    }
}

pub(crate) trait Observer: Send + Sync {
    fn changed(&self, tree: &Tree, change: &Change<'_>);
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
enum Search {
    #[default]
    Unasked,
    Underway,
    Done,
}

#[derive(Default)]
pub(crate) struct Hardware {
    tree: Mutex<Tree>,
    observers: Mutex<Vec<Weak<dyn Observer>>>,
    search: Mutex<Search>,
    found: Condvar,
    motors: Motors,
}

impl std::fmt::Debug for Hardware {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter
            .debug_struct("Hardware")
            .field("tree", &self.tree)
            .finish_non_exhaustive()
    }
}

impl Hardware {
    pub(crate) fn new(registry: &Registry) -> Self {
        let tree = Tree::of_machine();
        if let Err(status) = tree.describe(registry) {
            tracing::error!(%status, "failed to describe devices");
        }
        if let Err(status) = board::describe(registry) {
            tracing::error!(%status, "failed to describe the processors");
        }
        Self {
            tree: Mutex::new(tree),
            ..Self::default()
        }
    }

    fn look(&self) {
        let mut search = self.search.lock();
        if *search == Search::Done {
            return;
        }
        if *search == Search::Unasked {
            *search = Search::Underway;
            drop(search);
            if let Err(status) = run_part(None, Some(gamepads::follow)) {
                tracing::error!(%status, "failed to look for devices");
                self.settle();
            }
            search = self.search.lock();
        }
        let is_underway = |search: &mut Search| *search == Search::Underway;
        let (_, waited) = self.found.wait_timeout_while(search, LIMIT, is_underway);
        if waited.timed_out() {
            tracing::error!("looking for devices takes too long");
        }
    }

    fn settle(&self) {
        *self.search.lock() = Search::Done;
        self.found.notify_all();
    }

    pub(crate) fn tree(&self) -> MutexGuard<'_, Tree> {
        self.look();
        self.tree.lock()
    }

    pub(crate) fn observe(&self, observer: Weak<dyn Observer>) -> MutexGuard<'_, Tree> {
        let tree = self.tree();
        let mut observers = self.observers.lock();
        observers.retain(|known| known.strong_count() > 0);
        observers.push(observer);
        tree
    }

    fn tell(&self, tree: &Tree, change: &Change<'_>) {
        let observers: Vec<_> = {
            let observers = self.observers.lock();
            observers.iter().filter_map(Weak::upgrade).collect()
        };
        for observer in observers {
            observer.changed(tree, change);
        }
    }

    fn arrive(&self, devices: &[Device]) {
        let session = Session::current();
        for device in devices {
            if let Err(status) = device.describe(&session.registry) {
                tracing::warn!(%status, "failed to describe device");
            }
        }
        {
            let mut tree = self.tree.lock();
            tree.devices.extend(devices.iter().cloned());
            self.tell(&tree, &Change::Arrived(devices));
        }
        self.tell_windows();
    }

    fn leave(&self, ids: &[String]) {
        {
            let mut tree = self.tree.lock();
            let left: Vec<Device> = tree
                .devices
                .extract_if(.., |device| ids.iter().any(|id| device.is(id)))
                .collect();
            self.tell(&tree, &Change::Left(&left));
        }
        self.tell_windows();
    }

    fn forget(&self, id: &str) -> Option<Device> {
        let mut tree = self.tree();
        let at = tree.devices.iter().position(|device| device.is(id))?;
        Some(tree.devices.remove(at))
    }

    pub(crate) fn device_arrived(&self, device: Device) {
        let stage = self.tree().device(&device.id).map(|known| known.stage);
        if stage == Some(Stage::Working) {
            return;
        }
        self.forget(&device.id);
        self.arrive(&[device]);
    }

    pub(crate) fn device_changed(&self, id: &str, changes: Vec<PropertyChange>) {
        let changed = {
            let mut tree = self.tree();
            let Some(device) = tree.device_mut(id) else {
                return;
            };
            device.properties.apply(changes);
            device.clone()
        };
        if let Err(status) = changed.describe(&Session::current().registry) {
            tracing::warn!(%status, "failed to describe device");
        }
    }

    pub(crate) fn device_planned(&self, device: Device) {
        self.forget(&device.id);
        self.tree().devices.push(device);
    }

    pub(crate) fn device_stopped(&self, id: &str, problem: u32) {
        let Some(device) = self.tree().device(id).cloned() else {
            return;
        };
        self.leave(&[id.to_owned()]);
        self.device_planned(Device {
            interfaces: Vec::new(),
            stage: Stage::Waiting(problem),
            ..device
        });
    }

    pub(crate) fn device_left(&self, id: &str) {
        self.leave(&[id.to_owned()]);
    }

    pub(crate) fn interface_changed(&self, id: &str, interface: Interface, is_there: bool) {
        {
            let mut tree = self.tree();
            let Some(device) = tree.device_mut(id) else {
                return;
            };
            device.interfaces.retain(|known| !known.is(&interface));
            if is_there {
                device.interfaces.push(interface.clone());
            }
            let changed = [Device {
                interfaces: vec![interface],
                ..device.clone()
            }];
            let change = if is_there {
                Change::Arrived(&changed)
            } else {
                Change::Left(&changed)
            };
            self.tell(&tree, &change);
        }
        self.tell_windows();
    }

    pub(crate) fn describe_interface(&self, id: &str, interface: &Interface) {
        let mut tree = self.tree();
        let Some(device) = tree.device_mut(id) else {
            return;
        };
        let known = device.interfaces.iter_mut();
        for known in known.filter(|known| known.is(interface)) {
            known.properties.clone_from(&interface.properties);
        }
    }

    fn tell_windows(&self) {
        if *self.search.lock() == Search::Done
            && let Some(subsystem) = &Session::current().subsystem
        {
            subsystem.devices_changed();
        }
    }

    pub(crate) fn behind(&self, path: &str) -> Result<Behind, NtStatus> {
        let tree = self.tree();
        let found = tree.interface(path);
        found
            .map(|(_, interface)| interface.behind.clone())
            .ok_or(NtStatus::OBJECT_NAME_NOT_FOUND)
    }
}

/// A device that speaks HID, for the part of the kernel that hands out what
/// such devices report.
#[derive(Clone, Debug)]
pub struct InputDevice {
    pub number: u32,
    /// The name programs open it by.
    pub path: String,
    /// The vendor, the product and its version.
    pub identity: [u16; 3],
    /// The page and the usage it is for.
    pub usage: [u16; 2],
    /// What `hid.dll` takes its reports apart with.
    pub preparsed: &'static [u8],
}

/// The gamepads there are.
pub fn gamepads() -> Vec<InputDevice> {
    const DESKTOP: u16 = 1;
    const GAMEPAD: u16 = 5;
    let tree = Session::current().hardware.tree();
    tree.interfaces(Some(interface::HID))
        .filter_map(|(device, interface)| match &interface.behind {
            Behind::Reports(gamepad) => Some(InputDevice {
                number: gamepad.number(),
                path: device.interface_path(interface),
                identity: [VENDOR, PRODUCT, VERSION],
                usage: [DESKTOP, GAMEPAD],
                preparsed: preparsed(),
            }),
            _ => None,
        })
        .collect()
}

/// Lists the interfaces of a class by the names programs open them with.
pub fn interfaces(class: rikka_nt_abi::Guid) -> Vec<String> {
    let tree = Session::current().hardware.tree();
    tree.interfaces(Some(class))
        .map(|(device, interface)| device.interface_path(interface))
        .collect()
}
