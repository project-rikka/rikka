mod device;
mod host;
mod library;
mod loader;
mod notices;
mod objects;
mod pages;
mod plug;
mod service;
mod signatures;
mod supply;
mod system_calls;
mod traces;

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::AtomicU64;

use rikka_nt_abi::NtStatus;
use rikka_nt_abi::memory::PAGE_SIZE;
use rikka_nt_ring0_abi::{KERNEL_BASE, KERNEL_PATH};
use rikka_nt_shared::{Condvar, Mutex, Private};

use self::device::Names;
use self::service::Service;
use crate::devices::{Device, Opening};
use crate::objects::{Foreign, Name, Object};
use crate::process::Process;
use crate::session::{Session, run_in_session};

const SYSTEM_SESSION: u32 = 0;

#[derive(Debug, Default)]
enum State {
    #[default]
    Resting,
    Starting,
    Running(Arc<Process>),
    Failed(NtStatus),
}

#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct Stamp {
    pub(crate) checksum: u32,
    pub(crate) time: u32,
    pub(crate) preferred_base: u64,
}

#[derive(Clone, Debug)]
pub(crate) struct Module {
    pub(crate) base: u64,
    pub(crate) len: u64,
    pub(crate) stamp: Stamp,
    pub(crate) path: String,
}

impl Module {
    fn of_kernel(len: u64) -> Self {
        Self {
            base: KERNEL_BASE,
            len,
            stamp: Stamp {
                preferred_base: KERNEL_BASE,
                ..Stamp::default()
            },
            path: KERNEL_PATH.to_owned(),
        }
    }
}

#[derive(Debug, Default)]
pub(crate) struct Drivers {
    kernel: Option<PathBuf>,
    names: Names,
    wanted: AtomicU64,
    modules: Mutex<Vec<Module>>,
    state: Mutex<State>,
    has_begun: Mutex<bool>,
    changed: Condvar,
}

impl Drivers {
    pub(crate) fn new(kernel: Option<PathBuf>) -> Self {
        Self {
            kernel,
            ..Self::default()
        }
    }

    fn kernel(&self) -> Option<&Path> {
        self.kernel.as_deref()
    }

    fn become_state(&self, state: State) {
        *self.state.lock() = state;
        self.changed.notify_all();
    }

    pub(crate) fn host(&self) -> Result<Arc<Process>, NtStatus> {
        let mut state = self.state.lock();
        if matches!(*state, State::Resting) {
            *state = State::Starting;
            drop(state);
            if let Err(status) = run_in_session(SYSTEM_SESSION, host::serve) {
                self.become_state(State::Failed(status));
                return Err(status);
            }
            state = self.state.lock();
        }
        let is_starting = |state: &mut State| matches!(state, State::Starting);
        let state = self.changed.wait_while(state, is_starting);
        match &*state {
            State::Running(process) => Ok(process.clone()),
            State::Failed(status) => Err(*status),
            State::Resting | State::Starting => Err(NtStatus::UNSUCCESSFUL),
        }
    }

    pub(crate) fn modules(&self) -> Vec<Module> {
        let modules = self.modules.lock().clone();
        if modules.is_empty() {
            return self.resting_kernel().into_iter().collect();
        }
        modules
    }

    fn resting_kernel(&self) -> Option<Module> {
        let len = std::fs::metadata(self.kernel()?).ok()?.len();
        Some(Module::of_kernel(len.next_multiple_of(PAGE_SIZE as u64)))
    }

    fn add_module(&self, module: &Module) {
        let _shared = Private::leave();
        self.modules.lock().push(module.clone());
    }

    fn forget_module(&self, base: u64) {
        self.modules.lock().retain(|module| module.base != base);
    }

    pub(crate) fn open(
        &self,
        path: &str,
        opening: &Opening,
    ) -> Option<Result<Arc<dyn Device>, NtStatus>> {
        let (device, rest) = self.names.find(path)?;
        Some(device::open(device, &rest, opening))
    }

    pub(crate) fn load(&self, service: &str) -> Result<(), NtStatus> {
        let service = Service::find(service)?;
        tracing::debug!(service.name, image = ?service.image, "driver wanted");
        let path = service.object_path();
        if service.is_provided() {
            Self::show(path);
            return Ok(());
        }
        let host = self.host()?;
        host.within(move |_| {
            let driver = host::with_loader(|loader| loader.load(&service))?;
            plug::begin_devices(&service.name, driver);
            Ok(())
        })?;
        Self::show(path);
        Ok(())
    }

    fn show(path: String) {
        let object = Arc::new(Object::Foreign(Foreign {
            kind: "Driver",
            data: Arc::new(()),
        }));
        Session::current().namespace.add_permanent(&path, object);
    }

    fn within_host(
        &self,
        act: impl FnOnce() -> Result<(), NtStatus> + Send + 'static,
    ) -> Result<(), NtStatus> {
        self.host()?.within(move |_| act())
    }

    fn drive(
        &self,
        service: &Service,
        act: impl FnOnce(u64) -> Result<(), NtStatus> + Send + 'static,
    ) -> Result<(), NtStatus> {
        let wanted = service.clone();
        self.within_host(move || {
            let driver = host::with_loader(|loader| loader.driver(&wanted))?;
            act(driver)
        })?;
        let path = service.object_path();
        let namespace = &Session::current().namespace;
        if namespace.open(&Name::absolute(path.clone())).is_err() {
            Self::show(path);
        }
        Ok(())
    }

    fn start_with_system(&self) {
        let mut has_begun = self.has_begun.lock();
        let has_begun = std::mem::replace(&mut *has_begun, true);
        let tells_added = Session::current().volume.layers().has_base();
        if has_begun || !tells_added || self.kernel().is_none() {
            return;
        }
        for service in Service::all_that_start_with_system() {
            if let Err(status) = self.load(&service) {
                tracing::warn!(service, %status, "driver did not start with Windows");
            }
        }
        for (id, _) in plug::registered().iter().filter(|(_, service)| {
            let service = service.as_deref();
            service.is_some_and(Service::is_added_by_name)
        }) {
            let begun = plug::create(id, false, false).and_then(|id| plug::start(&id));
            if let Err(status) = begun {
                tracing::warn!(id, %status, "device did not start with Windows");
            }
        }
    }

    fn running(&self) -> Option<Arc<Process>> {
        match &*self.state.lock() {
            State::Running(host) => Some(host.clone()),
            _ => None,
        }
    }

    pub(crate) fn unload(&self, service: &str) -> Result<(), NtStatus> {
        let service = Service::find(service)?;
        if !service.is_provided() {
            let host = self.running().ok_or(NtStatus::OBJECT_NAME_NOT_FOUND)?;
            let name = service.name.clone();
            host.within(move |_| host::with_loader(|loader| loader.unload(&name)))?;
        }
        let namespace = &Session::current().namespace;
        if let Ok(object) = namespace.open(&Name::absolute(service.object_path())) {
            namespace.remove(&object);
        }
        Ok(())
    }
}

pub(crate) use notices::{
    FileDeed, FileWish, KeyDeed, Subject, file_asked, file_closed, file_used, forget_pages,
    handle_duplicated, handle_opened, image_mapped, key_asked, process_begins, process_ends,
    system_ends, thread_begins, thread_ends, wants_processes, wants_threads,
};

pub(crate) fn start_with_system() {
    current().start_with_system();
}

pub(crate) fn is_host() -> bool {
    current().running().is_some_and(|host| host.is_current())
}

pub(crate) fn system_process(id: u64) -> Option<Arc<Process>> {
    const SYSTEM: u64 = 4;
    let host = current().running().filter(|_| id == SYSTEM)?;
    host.is_current().then_some(host)
}

pub(crate) use plug::{
    create as create_device, start as start_device, stop as stop_device,
    uninstall as uninstall_device,
};
pub(crate) use signatures::are_checked;
pub(crate) use system_calls::{acting_thread_id, calling_client};

pub(crate) fn modules() -> Vec<Module> {
    current().modules()
}

pub(crate) fn current() -> &'static Drivers {
    &Session::current().drivers
}
