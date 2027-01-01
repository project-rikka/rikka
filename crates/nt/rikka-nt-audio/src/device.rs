use std::sync::Arc;

use rikka_nt_com::{Class, Guid, HResult, Interface, Outcome, hand_out, status_of, text_at, this};
use rikka_nt_kernel::function_table;
use rikka_nt_kernel::subsystem::User;

use crate::client::AudioClient;
use crate::endpoint::{Direction, Endpoint};
use crate::loudness::Loudness;
use crate::property::Properties;
use crate::session::SessionManager;
use crate::text::give;
use crate::{client, events, loudness, session};

pub(crate) const ENUMERATOR_CLASS: Guid = Guid::new("bcde0395-e52f-467c-8e3d-c4579291692e");

const ACTIVE: u32 = 1;

const DEVICE_ENUMERATOR: Interface = Interface {
    id: Guid::new("a95664d2-9614-4f35-a746-de8db63617e6"),
    extends: &[],
    methods: || {
        function_table! {
            EnumAudioEndpoints => endpoints,
            GetDefaultAudioEndpoint => default_endpoint,
            GetDevice => endpoint,
            RegisterEndpointNotificationCallback => events::register,
            UnregisterEndpointNotificationCallback => events::unregister,
        }
        .to_vec()
    },
};

const PNP_DEVICE_ENUMERATOR: Interface = Interface {
    id: Guid::new("3e52272f-3c89-45f8-be26-cb3b91ab42a0"),
    extends: &[],
    methods: || {
        function_table! {
            EnumDevnodes => devices_of_category,
            EnumDeviceInterfaces => devices_of_category,
            GetDeviceInterfaceFromPnpId => device_by_path,
            RegisterPnpHandleNotificationCallback => watch_device,
            UnregisterPnpHandleNotificationCallback => watch_device,
            GetDevnodeFromDeviceInstanceId => device_by_path,
            EnumDeviceInterfaces2 => devices_of_category_in_state,
        }
        .to_vec()
    },
};

const DEVICE_COLLECTION: Interface = Interface {
    id: Guid::new("0bd7a1be-7a1a-44db-8397-cc5392387b5e"),
    extends: &[],
    methods: || {
        function_table! {
            GetCount => count,
            Item => item,
        }
        .to_vec()
    },
};

const DEVICE: Interface = Interface {
    id: Guid::new("d666063f-1587-4e43-81f1-b948e807363f"),
    extends: &[],
    methods: || {
        function_table! {
            Activate => activate,
            OpenPropertyStore => properties,
            GetId => id,
            GetState => state,
        }
        .to_vec()
    },
};

const ENDPOINT: Interface = Interface {
    id: Guid::new("1be09788-6894-4089-8586-9a2a6c265ac5"),
    extends: &[],
    methods: || function_table! { GetDataFlow => data_flow, }.to_vec(),
};

#[derive(Debug)]
struct Enumerator;

impl Class for Enumerator {
    const INTERFACES: &'static [&'static Interface] = &[&DEVICE_ENUMERATOR, &PNP_DEVICE_ENUMERATOR];
}

#[derive(Debug)]
struct Collection(Vec<Endpoint>);

impl Class for Collection {
    const INTERFACES: &'static [&'static Interface] = &[&DEVICE_COLLECTION];
}

#[derive(Clone, Debug)]
pub(crate) struct Device {
    pub(crate) endpoint: Endpoint,
    pub(crate) is_default: bool,
}

impl Class for Device {
    const INTERFACES: &'static [&'static Interface] = &[&DEVICE, &ENDPOINT];
}

impl Device {
    pub(crate) fn default(direction: Direction) -> Outcome<Self> {
        Endpoint::default(direction)?
            .map(|endpoint| Self {
                endpoint,
                is_default: true,
            })
            .ok_or(HResult::NOT_FOUND)
    }

    pub(crate) fn activate(&self, id: &Guid, to: User<u64>) -> Outcome {
        if client::INTERFACES.contains(id) {
            hand_out(Arc::new(AudioClient::new(self.clone())), id, to)
        } else if session::MANAGERS.contains(id) {
            hand_out(Arc::new(SessionManager::new(self.clone())), id, to)
        } else if loudness::INTERFACES.contains(id) {
            hand_out(Arc::new(Loudness::new(self.clone())), id, to)
        } else {
            tracing::debug!(%id, "sound device has no such interface");
            let _ = rikka_nt_kernel::subsystem::Width::of_process().write(to.address(), 0);
            Err(HResult::NO_INTERFACE)
        }
    }
}

pub(crate) fn enumerator(id: &Guid, to: User<u64>) -> Outcome {
    hand_out(Arc::new(Enumerator), id, to)
}

pub(crate) fn enumerator_of_library(to: User<u64>) -> u32 {
    status_of(enumerator(&DEVICE_ENUMERATOR.id, to))
}

fn endpoints(_enumerator: u64, flow: u32, states: u32, to: User<u64>) -> u32 {
    const ALL: u32 = 2;
    let done = || {
        let mut found = Vec::new();
        if states & ACTIVE != 0 {
            for direction in Direction::BOTH {
                if flow == ALL || flow == direction.flow() {
                    found.extend(Endpoint::all(direction)?);
                }
            }
        }
        hand_out(Arc::new(Collection(found)), &DEVICE_COLLECTION.id, to)
    };
    status_of(done())
}

fn default_endpoint(_enumerator: u64, flow: u32, _role: u32, to: User<u64>) -> u32 {
    let done = || {
        let direction = Direction::from_flow(flow).ok_or(HResult::INVALID_ARGUMENT)?;
        hand_out(Arc::new(Device::default(direction)?), &DEVICE.id, to)
    };
    status_of(done())
}

fn devices_of_category(_enumerator: u64, _category: User<Guid>, to: User<u64>) -> u32 {
    let none = Arc::new(Collection(Vec::new()));
    status_of(hand_out(none, &DEVICE_COLLECTION.id, to))
}

fn devices_of_category_in_state(
    enumerator: u64,
    _state: u32,
    category: User<Guid>,
    to: User<u64>,
) -> u32 {
    devices_of_category(enumerator, category, to)
}

fn device_by_path(_enumerator: u64, _path: u64, to: User<u64>) -> u32 {
    let done = || {
        rikka_nt_kernel::subsystem::Width::of_process().write(to.address(), 0)?;
        Err(HResult::NOT_FOUND)
    };
    status_of(done())
}

fn watch_device(_enumerator: u64, _id: u64, _client: u64) -> u32 {
    status_of(Err(HResult::NOT_FOUND))
}

pub(crate) fn give_device(id: &str, to: User<u64>) -> Outcome {
    let endpoint = Endpoint::find(id)?.ok_or(HResult::NOT_FOUND)?;
    let default = Endpoint::default(endpoint.direction)?;
    let device = Device {
        is_default: default.as_ref() == Some(&endpoint),
        endpoint,
    };
    hand_out(Arc::new(device), &DEVICE.id, to)
}

fn endpoint(_enumerator: u64, id: u64, to: User<u64>) -> u32 {
    let done = || give_device(&text_at(id)?, to);
    status_of(done())
}

fn count(collection: u64, to: User<u32>) -> u32 {
    let done = || {
        to.write(this::<Collection>(collection)?.0.len() as u32)?;
        Ok(HResult::OK)
    };
    status_of(done())
}

fn item(collection: u64, index: u32, to: User<u64>) -> u32 {
    let done = || {
        let collection = this::<Collection>(collection)?;
        let endpoint = collection
            .0
            .get(index as usize)
            .ok_or(HResult::INVALID_ARGUMENT)?;
        let device = Device {
            endpoint: endpoint.clone(),
            is_default: false,
        };
        hand_out(Arc::new(device), &DEVICE.id, to)
    };
    status_of(done())
}

fn activate(device: u64, id: User<Guid>, _context: u32, _parameters: u64, to: User<u64>) -> u32 {
    let done = || this::<Device>(device)?.activate(&id.read()?, to);
    status_of(done())
}

fn properties(device: u64, _access: u32, to: User<u64>) -> u32 {
    let done = || {
        let store = Properties::of(&this::<Device>(device)?.endpoint);
        hand_out(store, &Properties::INTERFACES[0].id, to)
    };
    status_of(done())
}

fn id(device: u64, to: User<u64>) -> u32 {
    let done = || give(&this::<Device>(device)?.endpoint.id(), to);
    status_of(done())
}

fn state(device: u64, to: User<u32>) -> u32 {
    const UNPLUGGED: u32 = 8;
    let done = || {
        let device = this::<Device>(device)?;
        let is_there = Endpoint::find(&device.endpoint.id())?.is_some();
        to.write(if is_there { ACTIVE } else { UNPLUGGED })?;
        Ok(HResult::OK)
    };
    status_of(done())
}

fn data_flow(device: u64, to: User<u32>) -> u32 {
    let done = || {
        to.write(this::<Device>(device)?.endpoint.direction.flow())?;
        Ok(HResult::OK)
    };
    status_of(done())
}
