use std::collections::VecDeque;
use std::sync::{Arc, Weak};

use rikka_nt_abi::{Guid, Handle, NtStatus};
use rikka_nt_shared::{Mutex, OnceLock};

use super::input::Input;
use crate::devices::{Control, Device};
use crate::files::File;
use crate::hardware::{self, Change, Observer, Tree};
use crate::io::{Progress, Request};
use crate::process::Process;
use crate::session::Session;
use crate::states::{Instance, StateName};
use crate::text::to_utf16_bytes;

mod call {
    pub(super) const REGISTER: u32 = 0x0047_0800;
    pub(super) const NEXT_EVENTS: u32 = 0x0047_0804;
    pub(super) const VETO: u32 = 0x0047_0808;
    pub(super) const UNREGISTER: u32 = 0x0047_080c;
}

const INTERFACE_ARRIVED: Guid = Guid::new("cb3a4004-46f0-11d0-b08f-00609713053f");
const INTERFACE_LEFT: Guid = Guid::new("cb3a4005-46f0-11d0-b08f-00609713053f");
const DEVICE_IS_GONE: Guid = Guid::new("cb3a4008-46f0-11d0-b08f-00609713053f");

mod category {
    pub(super) const OPEN_DEVICE: u32 = 1;
    pub(super) const INTERFACE: u32 = 2;
    pub(super) const ENUMERATED: u32 = 4;
    pub(super) const REMOVED: u32 = 10;
    pub(super) const STARTED: u32 = 11;
}

mod filter {
    pub(super) const INTERFACE: u32 = 0;
    pub(super) const HANDLE: u32 = 1;
    pub(super) const INSTANCE: u32 = 2;
}

#[derive(Debug)]
enum Interest {
    Interfaces(Option<Guid>),
    Open(Option<String>),
    Devices(Option<String>),
}

#[derive(Debug)]
struct Registration {
    interest: Interest,
    name: StateName,
}

#[derive(Debug)]
pub(super) struct Arrivals {
    me: Weak<Self>,
    registration: OnceLock<Registration>,
    events: Mutex<VecDeque<Vec<u8>>>,
}

fn event(category: u32, what: Guid, kind: u32, subject: &[u8]) -> Vec<u8> {
    const HEAD_LEN: usize = 0x24;
    const WANTS_NO_ANSWER: u32 = 0;
    let len = (HEAD_LEN + subject.len()) as u32;
    let mut event = Vec::with_capacity(len as usize);
    for word in [len, WANTS_NO_ANSWER, category] {
        event.extend(word.to_le_bytes());
    }
    event.extend(what.0);
    event.extend(kind.to_le_bytes());
    event.extend(0u32.to_le_bytes());
    event.extend(subject);
    event
}

fn terminated(text: &str) -> Vec<u8> {
    to_utf16_bytes(&format!("{text}\0"))
}

impl Interest {
    fn read(bytes: &[u8]) -> Result<Self, NtStatus> {
        const PROGRAM_LEN: usize = 0x208;
        const TAKES_ALL_INTERFACES: u32 = 1;
        const TAKES_ALL_DEVICES: u32 = 2;
        let bytes = bytes.get(PROGRAM_LEN..);
        let mut input = Input::new(bytes.ok_or(NtStatus::INVALID_PARAMETER)?);
        input.skip()?;
        let flags = input.word()?;
        let kind = input.word()?;
        input.skip()?;
        match kind {
            filter::INTERFACE => {
                let class = input.id()?;
                let takes_all = flags & TAKES_ALL_INTERFACES != 0;
                Ok(Self::Interfaces((!takes_all).then_some(class)))
            }
            filter::HANDLE => {
                let handle = Handle(input.word()?.into());
                let object = Process::current().handles.get(handle)?;
                let device = object.expect::<File>()?.device();
                Ok(Self::Open(device.and_then(|device| device.instance())))
            }
            filter::INSTANCE => {
                let mut units = Vec::new();
                loop {
                    match input.half()? {
                        0 => break,
                        unit => units.push(unit),
                    }
                }
                let id = String::from_utf16(&units).map_err(|_| NtStatus::INVALID_PARAMETER)?;
                let takes_all = flags & TAKES_ALL_DEVICES != 0;
                Ok(Self::Devices((!takes_all).then_some(id)))
            }
            _ => Err(NtStatus::INVALID_PARAMETER),
        }
    }

    fn events(&self, device: &hardware::Device, is_arrival: bool) -> Vec<Vec<u8>> {
        match self {
            Self::Interfaces(class) => {
                let what = if is_arrival {
                    INTERFACE_ARRIVED
                } else {
                    INTERFACE_LEFT
                };
                let is_meant = |interface: &&hardware::Interface| {
                    class.is_none_or(|class| interface.class == class)
                };
                let tell = |interface: &hardware::Interface| {
                    let path = device.interface_path(interface);
                    let subject = [&interface.class.0[..], &terminated(&path)].concat();
                    event(category::INTERFACE, what, filter::INTERFACE, &subject)
                };
                device
                    .interfaces
                    .iter()
                    .filter(is_meant)
                    .map(tell)
                    .collect()
            }
            Self::Open(Some(id)) if !is_arrival && device.is(id) => {
                const NO_NAME: u32 = u32::MAX;
                let mut subject = vec![0; size_of::<Guid>()];
                subject.extend(NO_NAME.to_le_bytes());
                subject.extend(0u32.to_le_bytes());
                vec![event(
                    category::OPEN_DEVICE,
                    DEVICE_IS_GONE,
                    filter::HANDLE,
                    &subject,
                )]
            }
            Self::Open(_) => Vec::new(),
            Self::Devices(id) => {
                if id.as_deref().is_some_and(|id| !device.is(id)) {
                    return Vec::new();
                }
                let categories: &[u32] = if is_arrival {
                    &[category::ENUMERATED, category::STARTED]
                } else {
                    &[category::REMOVED]
                };
                let subject = terminated(&device.id);
                let tell =
                    |category: &u32| event(*category, Guid::default(), filter::INSTANCE, &subject);
                categories.iter().map(tell).collect()
            }
        }
    }
}

impl Arrivals {
    pub(super) fn open() -> Arc<Self> {
        Arc::new_cyclic(|me| Self {
            me: me.clone(),
            registration: OnceLock::new(),
            events: Mutex::default(),
        })
    }

    fn register(&self, input: &[u8]) -> Result<Vec<u8>, NtStatus> {
        const TEMPORARY: u32 = 3;
        const FOR_ALL: u32 = 0;
        let interest = Interest::read(input)?;
        let name = StateName::new(TEMPORARY, FOR_ALL, false);
        let registration = Registration { interest, name };
        self.registration
            .set(registration)
            .map_err(|_| NtStatus::INVALID_DEVICE_REQUEST)?;
        let me = self.me.clone();
        drop(Session::current().hardware.observe(me));
        Ok(name.0.to_le_bytes().to_vec())
    }

    fn next(&self, capacity: usize) -> Result<Vec<u8>, NtStatus> {
        const COUNT_LEN: usize = 4;
        let mut events = self.events.lock();
        let mut bytes = vec![0; COUNT_LEN];
        let mut count = 0u32;
        while let Some(event) = events.front() {
            if bytes.len() + event.len() > capacity {
                break;
            }
            bytes.extend(event);
            events.pop_front();
            count += 1;
        }
        if count == 0 && !events.is_empty() {
            return Err(NtStatus::BUFFER_TOO_SMALL);
        }
        bytes[..COUNT_LEN].copy_from_slice(&count.to_le_bytes());
        Ok(bytes)
    }
}

impl Observer for Arrivals {
    fn changed(&self, _tree: &Tree, change: &Change<'_>) {
        let Some(Registration { interest, name }) = self.registration.get() else {
            return;
        };
        let new = change
            .devices()
            .iter()
            .flat_map(|device| interest.events(device, change.is_arrival()));
        let len: usize = {
            let mut events = self.events.lock();
            let before = events.len();
            events.extend(new);
            if events.len() == before {
                return;
            }
            events.iter().map(Vec::len).sum()
        };
        let data = (len as u32 + 4).to_le_bytes().to_vec();
        let states = &Session::current().states;
        if let Err(status) = states.publish((*name, Instance::Everyone), data, None) {
            tracing::warn!(%status, "failed to tell of devices");
        }
    }
}

impl Device for Arrivals {
    fn control(&self, call: Control, _request: &Arc<Request>) -> Result<Progress, NtStatus> {
        match call.code {
            call::REGISTER => self.register(&call.input).map(Progress::done),
            call::NEXT_EVENTS => self.next(call.capacity).map(Progress::done),
            call::VETO | call::UNREGISTER => Ok(Progress::done(Vec::new())),
            _ => Err(NtStatus::INVALID_DEVICE_REQUEST),
        }
    }

    fn close(&self) {
        if let Some(registration) = self.registration.get() {
            let key = (registration.name, Instance::Everyone);
            Session::current().states.delete(&key);
        }
    }
}
