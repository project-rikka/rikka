use std::collections::{BTreeMap, BTreeSet, VecDeque};
use std::sync::Arc;
use std::sync::atomic::{AtomicU32, Ordering};
use std::time::Duration;

use rikka_nt_abi::NtStatus;
use rikka_nt_shared::Mutex;

use crate::logon;
use crate::parts::Parts;
use crate::process::Process;
use crate::registry::{Key, Registry};
use crate::session::{Session, run_beside_person, run_part};
use crate::states::StateName;
use crate::stations;
use crate::subsystem::last_error;
use crate::text::{from_utf16_bytes, to_utf16_bytes};
use crate::user_calls::{Library, UserCalls};

#[derive(Debug)]
struct Demand {
    service: &'static str,
    interfaces: &'static [&'static str],
    names: &'static [&'static str],
}

const KEEPER_OF_SESSIONS: &str = "LSM";
const KEEPER_OF_USERS: &str = "UserManager";
const KEEPER_OF_SIGN_INS: &str = "TokenBroker";
const FIREWALL: &str = "mpssvc";

const DEMANDS: [Demand; 11] = [
    Demand {
        service: "AudioEndpointBuilder",
        interfaces: &["0b09de02-03fb-4767-8205-66ce2cd06767"],
        names: &["\\RPC Control\\AudioEndpointBuilderClientRpc"],
    },
    Demand {
        service: "Audiosrv",
        interfaces: &[
            "910562c3-ebd9-46b9-baba-1d45842a0ceb",
            "923f85b3-bbee-4edf-8059-f569fa64a027",
            "aebc0c90-f3f5-461e-a060-3f3a2e0d9401",
            "c7ce3826-891f-4376-b161-c63d2403142c",
            "cba4c918-e55a-46ee-aa62-cade158e9165",
            "d574d111-6126-49d7-9b86-4de6b650d4fc",
        ],
        names: &["\\RPC Control\\AudioClientRpc"],
    },
    Demand {
        service: "BrokerInfrastructure",
        interfaces: &[
            "082a3471-31b6-422a-b931-a54401960c62",
            "0d47017b-b33b-46ad-9e18-fe96456c5078",
            "0ff1f646-13bb-400a-ab50-9a78f2b7a85a",
            "178d84be-9291-4994-82c6-3f909aca5a03",
            "2c7fd9ce-e706-4b40-b412-953107ef9bb0",
            "4dace966-a243-4450-ae3f-9b7bcb5315b8",
            "4ed8abcc-f1e2-438b-981f-bb0e8abc010c",
            "6982a06e-5fe2-46b1-b39c-a2c545bfa069",
            "95406f0b-b239-4318-91bb-cea3a46ff0dc",
            "dd59071b-3215-4c59-8481-972edadc0f6a",
            "e53d94ca-7464-4839-b044-09a2fb8b3ae5",
            "fae436b0-b864-4a87-9eda-298547cd82f2",
        ],
        names: &[],
    },
    Demand {
        service: "Dhcp",
        interfaces: &[
            "3c4728c5-f0ab-448b-bda1-6ce01eb0a6d5",
            "3c4728c5-f0ab-448b-bda1-6ce01eb0a6d6",
        ],
        names: &["\\RPC Control\\dhcpcsvc", "\\RPC Control\\dhcpcsvc6"],
    },
    Demand {
        service: "Dnscache",
        interfaces: &[
            "30adc50c-5cbc-46ce-9a0e-91914789e23c",
            "45776b01-5956-4485-9f80-f428f7d60129",
            "4f361416-bd16-44a5-ab86-e8bf3a86410d",
            "ba26f803-f095-40e9-b5e1-0afc44e18479",
        ],
        names: &["\\RPC Control\\DNSResolver"],
    },
    Demand {
        service: "EventLog",
        interfaces: &[
            "82273fdc-e32a-18c3-3f78-827929dc23ea",
            "f6beaff7-1e19-4fbb-9f8f-b89e2018337c",
        ],
        names: &["\\RPC Control\\eventlog", "\\PIPE\\eventlog"],
    },
    Demand {
        service: KEEPER_OF_SESSIONS,
        interfaces: &[
            "11899a43-2b68-4a76-92e3-a3d6ad8c26ce",
            "11f25515-c879-400a-989e-b074d5f092fe",
            "1e665584-40fe-4450-8f6e-802362399694",
            "201ef99a-7fa0-444c-9399-19ba84f12a1a",
            "484809d6-4239-471b-b5bc-61df8c23ac48",
            "53825514-1183-4934-a0f4-cfdc51c3389b",
            "88143fd0-c28d-4b2b-8fef-8d882f6a9390",
            "c2d15ccf-a416-46dc-ba58-4624ac7a9123",
            "c938b419-5092-4385-8360-7cdc9625976a",
            "e3907f22-c899-44e7-9d11-9d8b3d924832",
        ],
        names: &[
            "\\BaseNamedObjects\\TermSrvReadyEvent",
            "\\RPC Control\\LSMApi",
            "\\PIPE\\LSM_API_service",
        ],
    },
    Demand {
        service: "nsi",
        interfaces: &["7ea70bcf-48af-4f6a-8968-6a440754d5fa"],
        names: &[],
    },
    Demand {
        service: "ProfSvc",
        interfaces: &["326731e3-c1c0-4a69-ae20-7d9044a4ea5c"],
        names: &[],
    },
    Demand {
        service: "Spooler",
        interfaces: &[
            "0b6edbfa-4a24-4fc6-8a23-942b1eca65d1",
            "12345678-1234-abcd-ef00-0123456789ab",
            "4a452661-8290-4b36-8fbe-7f4093a94978",
            "76f03f96-cdfd-44fc-a22c-64950a001209",
            "ae33069b-a2a8-46ee-a235-ddfd339be281",
        ],
        names: &["\\PIPE\\spoolss"],
    },
    Demand {
        service: KEEPER_OF_USERS,
        interfaces: &[
            "0d3c7f20-1c8d-4654-a1b3-51563b298bda",
            "b18fbab6-56f8-4702-84e0-41053293a869",
        ],
        names: &[],
    },
];

const BASIC_SERVICES: [&str; 3] = ["DcomLaunch", "RpcEptMapper", "RpcSs"];
const INDEXER: &str = "WSearch";

pub(crate) fn leave_idle(system: &Arc<Key>) -> Result<(), NtStatus> {
    const ON_DEMAND: [u8; 4] = 3u32.to_le_bytes();
    const NEVER: [u8; 4] = 4u32.to_le_bytes();
    let Some(services) = system
        .subkey("ControlSet001")?
        .and_then(|set| set.subkey("Services").transpose())
        .transpose()?
    else {
        return Ok(());
    };
    for name in services.subkey_names()?.iter() {
        if BASIC_SERVICES.contains(&name.as_str()) {
            continue;
        }
        let Some(service) = services.subkey(name)? else {
            continue;
        };
        let start = service.value(START);
        if start.is_some_and(|start| start.data == BY_ITSELF) {
            let start = if name.eq_ignore_ascii_case(INDEXER) {
                NEVER
            } else {
                ON_DEMAND
            };
            service.preset_value(START.to_owned(), NUMBER, start.to_vec());
        }
    }
    Ok(())
}

fn is_of_windows(service: &Key) -> bool {
    const PLACES: [&str; 3] = ["system32", "%systemroot%", "\\windows\\"];
    let Some(image) = service.value("ImagePath") else {
        return true;
    };
    let image = from_utf16_bytes(&image.data).unwrap_or_default();
    let image = image.to_lowercase();
    PLACES.iter().any(|place| image.contains(place))
}

fn put_off(services: &Key) -> Result<Vec<String>, NtStatus> {
    const DELAYED: &str = "DelayedAutostart";
    let mut foreign = Vec::new();
    for name in services.subkey_names()?.iter() {
        if BASIC_SERVICES.contains(&name.as_str()) {
            continue;
        }
        let service = services.subkey(name)?;
        let service = service.filter(|service| {
            let start = service.value(START);
            start.is_some_and(|start| start.data == BY_ITSELF)
        });
        if let Some(service) = service {
            let delayed = 1u32.to_le_bytes().to_vec();
            service.set_value(DELAYED.to_owned(), NUMBER, delayed);
            if !is_of_windows(&service) {
                foreign.push(name.clone());
            }
        }
    }
    Ok(foreign)
}

const SILENT_DEPENDENCIES: [(&str, &str); 4] = [
    ("AppXSvc", FIREWALL),
    (FIREWALL, "Dhcp"),
    ("Schedule", "BrokerInfrastructure"),
    ("Schedule", KEEPER_OF_USERS),
];

pub(crate) fn declare_dependencies(system: &Arc<Key>) -> Result<(), NtStatus> {
    const DEPENDENCIES: &str = "DependOnService";
    const TEXTS: u32 = 7;
    let services = system.subkey("ControlSet001")?;
    let services = services.map(|set| set.subkey("Services")).transpose()?;
    let Some(services) = services.flatten() else {
        return Ok(());
    };
    for (service, needed) in SILENT_DEPENDENCIES {
        let Some(service) = services.subkey(service)? else {
            continue;
        };
        let known = service.value(DEPENDENCIES);
        let known = known.map_or_else(Vec::new, |value| value.data);
        let mut names = from_utf16_bytes(&known)?;
        if names.split('\0').any(|name| name == needed) {
            continue;
        }
        names.insert_str(0, &format!("{needed}\0"));
        if !names.ends_with("\0\0") {
            names.push('\0');
        }
        service.preset_value(DEPENDENCIES.to_owned(), TEXTS, to_utf16_bytes(&names));
    }
    Ok(())
}

const ENDPOINT_TRIGGERS: &str = "\\REGISTRY\\MACHINE\\SOFTWARE\\Microsoft\\Windows\\CurrentVersion\\\
    NetworkServiceTriggers\\Triggers";
const SERVICES: &str = "\\REGISTRY\\MACHINE\\SYSTEM\\ControlSet001\\Services";
const CONTROL: &str = "\\REGISTRY\\MACHINE\\SYSTEM\\ControlSet001\\Control";

const ENDPOINTS: &str = "\\RPC Control\\";
const START: &str = "Start";
const BY_ITSELF: [u8; 4] = 2u32.to_le_bytes();
const NUMBER: u32 = 4;
const SERVICE_DELAY: Duration = Duration::from_secs(10);

const INTERFACE_EVENT: &str = "bc90d167-9470-4139-a9ba-be0bbbf5b74d";
const INTERFACE_EVENT_BYTES: [u8; 16] = [
    0x67, 0xd1, 0x90, 0xbc, 0x70, 0x94, 0x39, 0x41, 0xa9, 0xba, 0xbe, 0x0b, 0xbb, 0xf5, 0xb7, 0x4d,
];
const PIPE_EVENT_BYTES: [u8; 16] = [
    0x31, 0xd1, 0x81, 0x1f, 0xac, 0x3f, 0x37, 0x45, 0x9e, 0x0c, 0x7e, 0x7b, 0x0c, 0x2f, 0x4b, 0x55,
];

fn wanted_by(trigger: &Key) -> Option<String> {
    const STATE_CHANGE: u32 = 7;
    let event = trigger.value("GUID")?.data;
    if trigger.value("Type")?.number() == Some(STATE_CHANGE) {
        let name = trigger.value("Data0")?.data;
        let name = name.as_slice().try_into().ok()?;
        return Some(state(StateName(u64::from_le_bytes(name))));
    }
    let subject = from_utf16_bytes(&trigger.value("Data0")?.data).ok()?;
    let subject = subject.trim_end_matches('\0').to_lowercase();
    if event == INTERFACE_EVENT_BYTES {
        Some(subject)
    } else if event == PIPE_EVENT_BYTES {
        Some(pipe(&subject))
    } else {
        None
    }
}

fn pipe(name: &str) -> String {
    format!("\\pipe\\{name}")
}

fn state(name: StateName) -> String {
    format!("\\state\\{:016x}", name.0)
}

const ASKED_BY_MANAGER: &str = "NcbService";

fn read_triggers(services: &Key) -> Result<BTreeMap<String, String>, NtStatus> {
    let mut found = BTreeMap::new();
    for service in services.subkey_names()?.iter() {
        if service == ASKED_BY_MANAGER {
            continue;
        }
        let triggers = services
            .subkey(service)?
            .and_then(|service| service.subkey("TriggerInfo").transpose())
            .transpose()?;
        let Some(triggers) = triggers else {
            continue;
        };
        for index in triggers.subkey_names()?.iter() {
            if let Some(wanted) = triggers.subkey(index)?.as_deref().and_then(wanted_by) {
                found.entry(wanted).or_insert_with(|| service.clone());
            }
        }
    }
    for demand in &DEMANDS {
        for wanted in demand.interfaces.iter().chain(demand.names) {
            let wanted = found.entry(wanted.to_lowercase());
            wanted.or_insert_with(|| demand.service.to_owned());
        }
    }
    Ok(found)
}

#[derive(Debug, Default)]
struct Queue {
    waiting: VecDeque<String>,
    starting: BTreeSet<String>,
    failed: BTreeSet<String>,
}

#[derive(Debug, Default)]
pub(crate) struct Demands {
    services: BTreeMap<String, String>,
    foreign: Mutex<Vec<String>>,
    list_cleared_by: AtomicU32,
    queue: Mutex<Queue>,
}

impl Demands {
    pub(crate) fn new(registry: &Registry) -> Result<Self, NtStatus> {
        let known = registry.open(None, SERVICES)?;
        let foreign = Mutex::new(put_off(&known)?);
        let delay = SERVICE_DELAY.as_millis() as u32;
        registry.open(None, CONTROL)?.set_value(
            "AutostartDelay".to_owned(),
            NUMBER,
            delay.to_le_bytes().to_vec(),
        );
        let services = read_triggers(&known)?;
        let demands = Self {
            services,
            foreign,
            list_cleared_by: AtomicU32::new(0),
            queue: Mutex::default(),
        };
        demands.list(registry)?;
        Ok(demands)
    }

    fn list(&self, registry: &Registry) -> Result<(), NtStatus> {
        let (triggers, _) = registry.create(None, ENDPOINT_TRIGGERS, false, "")?;
        let interfaces = triggers.add(INTERFACE_EVENT, None);
        for interface in self.services.keys().filter(|name| !name.starts_with('\\')) {
            interfaces.add(interface, None);
        }
        Ok(())
    }

    pub(crate) fn note_deleted(&self, key: &Key) {
        let list = key.path.strip_suffix(INTERFACE_EVENT);
        let list = list.map_or(&*key.path, |path| path.trim_end_matches('\\'));
        if list.eq_ignore_ascii_case(ENDPOINT_TRIGGERS) {
            let process = Process::current().id();
            self.list_cleared_by.store(process, Ordering::Release);
        }
    }

    pub(crate) fn note_wanted(&self, registry: &Registry, path: &str) -> Result<(), NtStatus> {
        const LIST: &str = "NetworkServiceTriggers";
        let cleared_by = self.list_cleared_by.load(Ordering::Acquire);
        if cleared_by == 0 || cleared_by == Process::current().id() || !path.contains(LIST) {
            return Ok(());
        }
        self.list_cleared_by.store(0, Ordering::Release);
        self.list(registry)
    }

    pub(crate) fn raise(&self, wanted: &str) -> bool {
        let service = self.services.get(&wanted.to_lowercase());
        if let Some(service) = service {
            self.ask(service);
        }
        service.is_some()
    }

    pub(crate) fn note_change(&self, name: StateName) {
        self.raise(&state(name));
    }

    pub(crate) fn meet_person(&self) -> Result<(), NtStatus> {
        self.ask(KEEPER_OF_SESSIONS);
        self.ask(KEEPER_OF_USERS);
        let session = Session::current();
        session.parts.wait_for_signal(stations::LET_IN)?;
        session.logon.wait_for_introduction();
        Ok(())
    }

    fn ask(&self, service: &str) {
        let mut queue = self.queue.lock();
        let is_known = queue.waiting.iter().any(|known| known == service);
        if is_known || queue.starting.contains(service) {
            return;
        }
        tracing::debug!(service, "service wanted");
        queue.failed.remove(service);
        queue.waiting.push_back(service.to_owned());
        drop(queue);
        if let Err(status) = run_part(None, Some(start_wanted)) {
            tracing::error!(service, %status, "failed to start service");
            let mut queue = self.queue.lock();
            let services = std::mem::take(&mut queue.waiting);
            queue.failed.extend(services);
            drop(queue);
            Session::current().parts.note_made();
        }
    }

    pub(crate) fn meet<T>(&self, name: &str, find: impl Fn() -> Option<T>) -> Option<T> {
        let is_of_system = Process::current().session() == 0;
        let Some(service) = self.services.get(&name.to_lowercase()) else {
            if !is_of_system && name.starts_with(ENDPOINTS) {
                self.hurry(name);
            }
            return None;
        };
        if Parts::contains_caller() || is_of_system && !Parts::have_basic_services() {
            return None;
        }
        self.ask(service);
        Session::current().parts.wait_for(|| {
            let queue = self.queue.lock();
            let has_failed = queue.failed.contains(service);
            drop(queue);
            find().map(Some).or_else(|| has_failed.then_some(None))
        })?
    }

    fn hurry(&self, missing: &str) {
        let foreign = std::mem::take(&mut *self.foreign.lock());
        for service in foreign {
            tracing::debug!(service, missing, "program may wait for service");
            self.ask(&service);
        }
    }

    fn next(&self) -> Option<String> {
        let mut queue = self.queue.lock();
        let next = queue.waiting.pop_front()?;
        queue.starting.insert(next.clone());
        Some(next)
    }

    fn finish(&self, service: String, is_started: bool) {
        let mut queue = self.queue.lock();
        queue.starting.remove(&service);
        if !is_started {
            queue.failed.insert(service);
        }
        drop(queue);
        Session::current().parts.note_made();
    }
}

pub(crate) fn note_program(line: &str) {
    let mut words = line.rsplit(' ');
    let (Some(service), Some("-s")) = (words.next(), words.next()) else {
        return;
    };
    match service {
        KEEPER_OF_SESSIONS => stations::expect_service(),
        KEEPER_OF_USERS => {
            if let Err(status) = run_beside_person(introduce_person) {
                tracing::error!(%status, "failed to announce logon");
                Session::current().logon.finish_introduction();
            }
        }
        KEEPER_OF_SIGN_INS => {
            Session::current().logon.wait_for_introduction();
            if let Err(status) = run_beside_person(logon::start_shell) {
                tracing::error!(%status, "failed to start shell");
            }
        }
        _ => {}
    }
}

fn introduce_person() -> u32 {
    let status = match wait_until_runs(KEEPER_OF_USERS) {
        Ok(()) => logon::announce(),
        Err(status) => {
            tracing::error!(%status, "manager of users does not run");
            status.0
        }
    };
    Session::current().logon.finish_introduction();
    status
}

fn start_wanted() -> u32 {
    let demands = &Session::current().demands;
    while let Some(service) = demands.next() {
        let started = start(&service);
        if let Err(status) = started {
            tracing::error!(service, %status, "failed to start service");
        }
        demands.finish(service, started.is_ok());
    }
    NtStatus::SUCCESS.0
}

fn open(calls: &UserCalls, service: &str, access: u64) -> Result<(Library, u64), NtStatus> {
    const CONNECT: u64 = 1;
    let library = calls.load("sechost.dll")?;
    let manager = calls.call(library, "OpenSCManagerW", &[0, 0, CONNECT])?;
    let name = calls.text(service)?;
    let service = calls.call(library, "OpenServiceW", &[manager, name, access])?;
    Ok((library, service))
}

fn wait_until_runs(service: &str) -> Result<(), NtStatus> {
    const QUERY: u64 = 0x1 | 0x4;
    const TELL_OF_RUNNING: u64 = 0x8;
    const RUNNING: u32 = 4;
    const LIMIT: Duration = Duration::from_secs(30);
    let calls = UserCalls::new()?;
    let (library, service) = open(&calls, service, QUERY)?;
    let arguments = [service, TELL_OF_RUNNING, LIMIT.as_millis() as u64, 0];
    match calls.call(library, "WaitServiceState", &arguments)? as u32 {
        RUNNING => Ok(()),
        state => {
            let error = last_error();
            tracing::error!(state, error, "service does not come to run");
            Err(NtStatus::UNSUCCESSFUL)
        }
    }
}

fn start(service: &str) -> Result<(), NtStatus> {
    const START: u64 = 0x10;
    const ALREADY_RUNNING: u32 = 1056;
    Session::current().parts.wait_for_basic_services()?;
    let calls = UserCalls::new()?;
    let (library, service) = open(&calls, service, START)?;
    let is_started = calls.call(library, "StartServiceW", &[service, 0, 0])? as u32 != 0;
    match last_error() {
        _ if is_started => Ok(()),
        ALREADY_RUNNING => Ok(()),
        error => {
            tracing::error!(error, "service manager refuses");
            Err(NtStatus::UNSUCCESSFUL)
        }
    }
}
