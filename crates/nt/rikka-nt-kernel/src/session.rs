use std::collections::{BTreeMap, HashMap};
use std::ffi::OsString;
use std::fs;
use std::io::{self, Read, Write};
use std::os::fd::{AsFd, OwnedFd};
use std::os::unix::ffi::{OsStrExt, OsStringExt};
use std::os::unix::net::{UnixListener, UnixStream};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, OnceLock, Weak};
use std::time::{Duration, Instant};

use rikka_nt_abi::NtStatus;
use rikka_nt_image::{FlatImage, Subsystem as ImageSubsystem};
use rikka_nt_shared::{Host, Mutex, Private, Server, on_server, prepare};

use crate::assemblies::DefaultContexts;
use crate::atoms::Atoms;
use crate::compatibility::Compatibility;
use crate::debugging::Debugged;
use crate::demand::Demands;
use crate::devices::console::Terminal;
use crate::devices::mailslot::Mailslots;
use crate::devices::network::NetworkState;
use crate::devices::pipe::Pipes;
use crate::devices::secrets::SessionSecrets;
use crate::drivers::Drivers;
use crate::drives::{self, Drives};
use crate::event_tracing::Tracing;
use crate::files::KnownNumbers;
use crate::files::OpenFiles;
use crate::files::journal::ChangeJournal;
use crate::founding;
use crate::hardware::Hardware;
use crate::images::{ImageStore, LoadedImage};
use crate::installation;
use crate::library;
use crate::logon::{Logon, known_account};
use crate::memory::AddressSpace;
use crate::narrow::Library;
use crate::nls::CodePages;
use crate::objects::{Namespace, Object, SyncDevice};
use crate::parts::Parts;
use crate::ports::Messages;
use crate::pressure;
use crate::process::{Arrival, Birth, Dispatchers, KernelRoutine, Parameters, Process, begin};
use crate::profile::Profile;
use crate::registry::Registry;
use crate::security::{Sid, Token};
use crate::shielding::expect_program;
use crate::states::States;
use crate::subsystem::Subsystem;
use crate::themes::Themes;
use crate::thread::Thread;
use crate::time_zone::TimeZone;
use crate::topology::Topology;
use crate::volume::Volume;
use crate::{Error, Result, processor, services, shared_data};
use rikka_nt_layers::Foundation;

const NTDLL: &str = "ntdll.dll";
const API_SETS: &str = "apisetschema.dll";
const API_SET_SECTION: [u8; 8] = *b".apiset\0";
const SOCKET: &str = "session";
const LOCK: &str = "lock";
const SERVER: &str = "server";
const LOG: &str = "log";
const STREAMS: usize = 3;
const WITH_CHILDREN: u8 = 1;
const HAS_WINDOW: u8 = 2;

#[derive(Debug)]
pub(crate) struct Session {
    pub(crate) build: u16,
    pub(crate) volume: Arc<Volume>,
    pub(crate) drives: Drives,
    pub(crate) drivers: Drivers,
    pub(crate) images: ImageStore,
    pub(crate) cache: PathBuf,
    pub(crate) profile: Profile,
    pub(crate) sync: SyncDevice,
    pub(crate) namespace: Namespace,
    pub(crate) registry: Registry,
    pub(crate) dispatchers: Dispatchers,
    pub(crate) narrow_library: rikka_nt_shared::OnceLock<Library>,
    pub(crate) subsystem: Option<Box<dyn Subsystem>>,
    pub(crate) api_sets: Vec<u8>,
    pub(crate) mapped: AddressSpace,
    pub(crate) pipes: Pipes,
    pub(crate) mailslots: Mailslots,
    pub(crate) open_files: OpenFiles,
    pub(crate) change_journal: ChangeJournal,
    pub(crate) messages: Messages,
    pub(crate) secrets: SessionSecrets,
    pub(crate) network: NetworkState,
    pub(crate) parts: Parts,
    pub(crate) demands: Demands,
    pub(crate) states: States,
    pub(crate) person: rikka_nt_shared::OnceLock<Sid>,
    pub(crate) logon: Logon,
    pub(crate) tracing: Tracing,
    pub(crate) default_contexts: DefaultContexts,
    pub(crate) code_pages: CodePages,
    pub(crate) themes: Themes,
    pub(crate) compatibility: Compatibility,
    pub(crate) atoms: Atoms,
    pub(crate) hardware: Hardware,
    pub(crate) numbers: KnownNumbers,
    times: AtomicU64,
    population: Mutex<Population>,
    pub(crate) restarts: AtomicBool,
}

#[derive(Debug, Default)]
struct Population {
    processes: BTreeMap<u32, Arc<Process>>,
    ended: BTreeMap<u32, Weak<Process>>,
    is_ending: bool,
}

static CURRENT: OnceLock<&'static Session> = OnceLock::new();

#[derive(Debug)]
pub(crate) struct Request {
    pub(crate) program: PathBuf,
    pub(crate) directory: PathBuf,
    pub(crate) arguments: Vec<OsString>,
    pub(crate) with_children: bool,
    pub(crate) has_window: bool,
    pub(crate) streams: [OwnedFd; STREAMS],
    pub(crate) resizes: Option<OwnedFd>,
}

#[derive(Debug)]
pub(crate) struct Place {
    pub(crate) root: PathBuf,
    pub(crate) base: Option<Foundation>,
    pub(crate) cache: PathBuf,
    pub(crate) runtime: PathBuf,
    pub(crate) libraries: Vec<library::Library>,
    pub(crate) library_folder: PathBuf,
    pub(crate) files: Vec<HostFile>,
    pub(crate) values: Vec<RegistryValue>,
    pub(crate) folders: Vec<SharedFolder>,
    pub(crate) driver_kernel: Option<PathBuf>,
}

/// A folder of the person on the host that is theirs in Windows as well.
#[derive(Clone, Debug)]
pub struct SharedFolder {
    /// What it is called in their folder in Windows, such as `Documents`.
    pub name: &'static str,
    pub folder: PathBuf,
}

/// A file of the host programs find on drive C:.
#[derive(Clone, Debug)]
pub struct HostFile {
    /// Where they find it, without the drive.
    pub place: String,
    pub file: PathBuf,
}

/// Whose part of the registry something is in.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RegistryRoot {
    Machine,
    Person,
}

/// A value of the registry.
#[derive(Clone, Debug)]
pub struct RegistryValue {
    pub root: RegistryRoot,
    pub key: String,
    pub name: &'static str,
    pub data: ValueData,
}

/// What a value of the registry holds.
#[derive(Clone, Debug)]
pub enum ValueData {
    Text(String),
    Bytes(Vec<u8>),
    Number(u32),
}

impl Session {
    pub(crate) fn current() -> &'static Self {
        CURRENT.get().expect("the kernel runs only in a session")
    }

    pub(crate) fn start(
        place: &Place,
        subsystem: Option<Box<dyn Subsystem>>,
    ) -> Result<&'static Self> {
        prepare();
        let _shared = Private::leave();
        let mut volume = Volume::layered(place.root.clone(), place.base.clone());
        library::install(&place.libraries, &place.library_folder, &mut volume)?;
        for HostFile { place, file } in &place.files {
            volume.provide(place, file.clone());
        }
        let images = ImageStore::new(&place.cache, volume.layers().clone())?;
        let mapped = AddressSpace::default();
        processor::expect_needed()?;
        Topology::current().keep_to_numbered()?;
        shared_data::install()?;
        let system = |name: &str| volume.resolve(&format!("Windows\\System32\\{name}"));
        let ntdll = images.open(&system(NTDLL))?;
        let base = ntdll.map(&mapped)?.start as u64;
        let flat = read_flat(&ntdll, &system(NTDLL))?;
        services::install(&flat).map_err(|source| Error::Image {
            path: system(NTDLL),
            source,
        })?;
        let dispatchers = Dispatchers::find(&flat, base)?;
        if let Some(subsystem) = &subsystem {
            let path = system(subsystem.library());
            let library = read_flat(&*images.open(&path)?, &path)?;
            services::connect(&library, &subsystem.services(), false)
                .map_err(|source| Error::Image { path, source })?;
        }
        let api_sets = read_api_sets(&images, &system(API_SETS))?;
        let profile = Profile::prepare(&volume)?;
        profile.share(&volume, &place.folders);
        let person = known_account(&volume);
        let registry = Registry::load(&volume, &profile, person.as_ref())?;
        let build = installation::build(&registry)?;
        shared_data::set_build(build);
        match installation::count_boot(&registry) {
            Ok(id) => shared_data::set_boot_id(id),
            Err(status) => tracing::error!(%status, "failed to count boot"),
        }
        registry.set_up(installation::chosen(&place.values, person.as_ref()));
        let hardware = Hardware::new(&registry);
        let demands = Demands::new(&registry)?;
        let sync = SyncDevice::open()?;
        let namespace = Namespace::new(build)?;
        for &(name, answer) in subsystem.iter().flat_map(|subsystem| subsystem.ports()) {
            namespace.add_port(name, answer);
        }
        let host = Arc::new(volume.beside("/"));
        let volume = Arc::new(volume);
        let drives = Drives::new(volume.clone(), host);
        drives.add_to(&namespace);
        let session = Self {
            build,
            volume,
            drives,
            drivers: Drivers::new(place.driver_kernel.clone()),
            numbers: KnownNumbers::default(),
            images,
            profile,
            namespace,
            sync,
            registry,
            dispatchers,
            narrow_library: rikka_nt_shared::OnceLock::new(),
            subsystem,
            api_sets,
            mapped,
            pipes: Pipes::default(),
            mailslots: Mailslots::default(),
            open_files: OpenFiles::default(),
            change_journal: ChangeJournal::default(),
            messages: Messages::default(),
            secrets: SessionSecrets::default(),
            network: NetworkState::default(),
            parts: Parts::default(),
            demands,
            states: States::default(),
            person: person.map_or_else(
                rikka_nt_shared::OnceLock::new,
                rikka_nt_shared::OnceLock::from,
            ),
            logon: Logon::default(),
            tracing: Tracing::new(),
            default_contexts: DefaultContexts::default(),
            code_pages: CodePages::default(),
            themes: Themes::default(),
            compatibility: Compatibility::default(),
            cache: place.cache.parent().unwrap_or(Path::new("/")).to_owned(),
            atoms: Atoms::default(),
            hardware,
            times: AtomicU64::new(0),
            population: Mutex::default(),
            restarts: AtomicBool::new(false),
        };
        let session = CURRENT.get_or_init(|| Box::leak(Box::new(session)));
        let zone = TimeZone::current();
        zone.publish(&session.registry);
        shared_data::set_time_zone(zone.active_bias_in_ticks(), zone.id());
        crate::cpu::install()?;
        if let Err(error) = drives::follow() {
            tracing::warn!("failed to follow drives: {error}");
        }
        if let Err(error) = pressure::start() {
            tracing::warn!("failed to watch memory: {error}");
        }
        Ok(session)
    }

    pub(crate) fn reserve_times(&self, now: u64, count: u64) -> u64 {
        let end = |last: u64| Some(last.max(now) + count);
        let last = self
            .times
            .try_update(Ordering::AcqRel, Ordering::Acquire, end)
            .unwrap_or_default();
        last.max(now)
    }

    pub(crate) fn device_path(&self, path: &Path) -> String {
        self.drives.place_of(path).device_path()
    }

    pub(crate) fn volume_of(&self, path: &Path) -> Arc<Volume> {
        self.drives.place_of(path).drive.volume.clone()
    }

    pub(crate) fn dos_path(&self, path: &Path) -> String {
        self.drives.place_of(path).dos_path()
    }

    #[must_use]
    pub(crate) fn admits(&self, process: Arc<Process>) -> bool {
        let mut population = self.population.lock();
        let is_admitted = !population.is_ending || process.is_of_person();
        if is_admitted {
            population.processes.insert(process.id(), process);
        }
        is_admitted
    }

    pub(crate) fn remove(&self, id: u32) -> Option<Arc<Process>> {
        self.states.forget(id);
        self.tracing.providers.forget_process(id);
        let mut population = self.population.lock();
        let process = population.processes.remove(&id)?;
        population
            .ended
            .retain(|_, process| process.strong_count() > 0);
        population.ended.insert(id, Arc::downgrade(&process));
        Some(process)
    }

    pub(crate) fn process(&self, id: u32) -> Option<Arc<Process>> {
        self.population.lock().processes.get(&id).cloned()
    }

    pub(crate) fn process_or_rest(&self, id: u32) -> Option<Arc<Process>> {
        let population = self.population.lock();
        let running = population.processes.get(&id).cloned();
        running.or_else(|| population.ended.get(&id)?.upgrade())
    }

    pub(crate) fn thread(&self, id: u32) -> Option<Arc<Thread>> {
        self.processes()
            .iter()
            .find_map(|process| process.threads.get(id))
    }

    pub(crate) fn processes(&self) -> Vec<Arc<Process>> {
        let population = self.population.lock();
        population.processes.values().cloned().collect()
    }
}

pub(crate) fn read_flat(image: &LoadedImage, path: &Path) -> Result<FlatImage> {
    FlatImage::from_bytes(image.read()?).map_err(|source| Error::Image {
        path: path.to_owned(),
        source,
    })
}

fn read_api_sets(images: &ImageStore, path: &Path) -> Result<Vec<u8>> {
    let schema = images.open(path)?;
    let section = schema
        .headers()
        .sections
        .iter()
        .find(|section| section.name == API_SET_SECTION)
        .ok_or_else(|| Error::Missing(path.to_owned()))?;
    let start = section.address as usize;
    let bytes = schema.read()?;
    Ok(bytes[start..start + section.size as usize].to_vec())
}

#[derive(Debug, Default)]
struct Reception {
    waiting: HashMap<u32, (UnixStream, bool)>,
    lingering: HashMap<u32, (UnixStream, NtStatus)>,
    last: Option<u32>,
    first: Option<u32>,
    failure: Option<Error>,
    lingers: bool,
    end: Option<Instant>,
}

const LINGERING: Duration = Duration::from_secs(300);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Standing {
    Person,
    Servant,
    System,
    SystemBesidePerson,
}

impl Standing {
    fn token(self) -> Token {
        match self {
            Self::Person | Self::Servant => Token::person(),
            Self::System => Token::system(),
            Self::SystemBesidePerson => Token::system_beside_person(),
        }
    }
}

#[derive(Clone, Debug)]
struct Errand {
    standing: Standing,
    routine: Option<KernelRoutine>,
    arrival: Option<Arc<Arrival>>,
}

impl From<Standing> for Errand {
    fn from(standing: Standing) -> Self {
        Self {
            standing,
            routine: None,
            arrival: None,
        }
    }
}

fn run(server: &mut Server, request: Request) -> Result<u32> {
    let session = Session::current();
    let is_system = session
        .parts
        .note_started(|program| session.volume.resolve(program) == request.program);
    let standing = if is_system {
        Standing::System
    } else {
        Standing::Person
    };
    start(server, request, standing.into())
}

fn start(server: &mut Server, request: Request, errand: Errand) -> Result<u32> {
    let Errand {
        standing,
        routine,
        arrival,
    } = errand;
    let _shared = Private::leave();
    let session = Session::current();
    let is_system = matches!(standing, Standing::System | Standing::SystemBesidePerson);
    let program = session.images.open(&request.program)?;
    let has_console = standing == Standing::Person
        && program.headers().subsystem == ImageSubsystem::WindowsConsole;
    let (parameters, handles, terminal) =
        Parameters::fresh(session, request, is_system, has_console)?;
    let streams = parameters.streams().into_iter();
    let streams: Vec<_> = streams
        .filter_map(|handle| handles.get(handle).ok())
        .collect();
    let terminal_files = terminal.iter().flat_map(Terminal::objects);
    let carried: Vec<_> = streams
        .iter()
        .chain(terminal_files)
        .filter_map(|object| match &**object {
            Object::File(file) => file.carried(),
            _ => None,
        })
        .collect();
    drop(streams);
    let protection = Parts::protection_of(program.path());
    if let Some(protection) = protection {
        expect_program(program.path(), protection)?;
    }
    let birth = Birth {
        program,
        parameters,
        handles,
        parent: 0,
        origin: None,
        protection,
        token: Arc::new(Object::Token(standing.token())),
        jobs: Vec::new(),
        debugged: Debugged::default(),
        terminal,
        is_suspended: false,
        is_servant: standing == Standing::Servant,
        routine,
        answer: arrival,
    };
    Ok(server.split(&carried, || begin(birth))?)
}

fn quiet_request(program: &str) -> io::Result<Request> {
    let program = Session::current().volume.resolve(program);
    let nothing = || {
        fs::File::options()
            .read(true)
            .write(true)
            .open("/dev/null")
            .map(OwnedFd::from)
    };
    let log = io::stderr().as_fd().try_clone_to_owned()?;
    Ok(Request {
        directory: program.parent().unwrap_or(Path::new("/")).to_owned(),
        program,
        arguments: Vec::new(),
        with_children: false,
        has_window: false,
        resizes: None,
        streams: [nothing()?, nothing()?, log],
    })
}

const KERNEL_HELPER: &str = "Windows\\System32\\svchost.exe";
const SHELL: &str = "Windows\\explorer.exe";

pub(crate) fn run_part(
    program: Option<&'static str>,
    routine: Option<KernelRoutine>,
) -> Result<(), NtStatus> {
    run_quietly(program.unwrap_or(KERNEL_HELPER), Standing::System, routine)
}

pub(crate) fn run_for_person(routine: KernelRoutine) -> Result<(), NtStatus> {
    run_quietly(KERNEL_HELPER, Standing::Servant, Some(routine))
}

pub(crate) fn run_program_for_person(program: &'static str) -> Result<(), NtStatus> {
    run_quietly(program, Standing::Servant, None)
}

pub(crate) fn run_beside_person(routine: KernelRoutine) -> Result<(), NtStatus> {
    run_quietly(KERNEL_HELPER, Standing::SystemBesidePerson, Some(routine))
}

pub(crate) fn run_as_shell(routine: KernelRoutine) -> Result<(), NtStatus> {
    run_quietly(SHELL, Standing::Servant, Some(routine))
}

fn run_quietly(
    program: &'static str,
    standing: Standing,
    routine: Option<KernelRoutine>,
) -> Result<(), NtStatus> {
    let errand = Errand {
        routine,
        ..standing.into()
    };
    send_out(program, errand)
}

pub(crate) fn run_in_session(
    session: u32,
    routine: KernelRoutine,
) -> Result<Arc<Process>, NtStatus> {
    let standing = match session {
        0 => Standing::System,
        _ => Standing::SystemBesidePerson,
    };
    let arrival = Arc::<Arrival>::default();
    let errand = Errand {
        standing,
        routine: Some(routine),
        arrival: Some(arrival.clone()),
    };
    send_out(KERNEL_HELPER, errand)?;
    Ok(arrival.wait()?.process)
}

fn send_out(program: &'static str, errand: Errand) -> Result<(), NtStatus> {
    let started = on_server(move |server| start(server, quiet_request(program)?, errand));
    match started {
        Ok(Ok(_)) => Ok(()),
        Ok(Err(error)) => {
            tracing::error!("failed to start part of the system: {error}");
            Err(NtStatus::UNSUCCESSFUL)
        }
        Err(_) => Err(NtStatus::UNSUCCESSFUL),
    }
}

pub(crate) fn start_helper(
    server: &mut Server,
    standing: Standing,
    routine: KernelRoutine,
) -> Result<u32> {
    let request = quiet_request(KERNEL_HELPER)?;
    let errand = Errand {
        routine: Some(routine),
        ..standing.into()
    };
    start(server, request, errand)
}

pub(crate) fn bury(process: u32, raw: i32) -> NtStatus {
    let status = status_of(raw);
    let session = Session::current();
    let id = Process::id_of(process);
    if let Some(process) = session.remove(id) {
        if let signal @ 1.. = libc::WTERMSIG(raw)
            && signal != libc::SIGKILL
        {
            tracing::warn!(signal, name = process.name(), "process was killed");
        }
        process.bury(status, session);
    } else if let Some(rest) = session.process_or_rest(id) {
        rest.reap();
    }
    status
}

fn has_programs() -> bool {
    let processes = Session::current().processes();
    processes.iter().any(|process| process.is_of_person())
}

fn end_system_alone() {
    if !has_programs() {
        end_system();
    }
}

pub(crate) fn end_system() {
    let (was_ending, left): (_, Vec<_>) = {
        let mut population = Session::current().population.lock();
        let was_ending = std::mem::replace(&mut population.is_ending, true);
        (was_ending, population.processes.values().cloned().collect())
    };
    if !was_ending {
        crate::drivers::system_ends();
        Session::current().registry.store_mounted();
    }
    for process in left {
        unsafe { libc::kill(process.host_id(), libc::SIGKILL) };
    }
}

fn status_of(raw: i32) -> NtStatus {
    if libc::WIFEXITED(raw) {
        NtStatus(libc::WEXITSTATUS(raw) as u32)
    } else {
        NtStatus::ACCESS_VIOLATION
    }
}

impl Reception {
    fn dismiss(&mut self) {
        if self.lingering.is_empty() {
            return;
        }
        let processes = Session::current().processes();
        self.lingering.retain(|origin, (stream, status)| {
            let is_left = processes.iter().any(|process| process.origin == *origin);
            if !is_left {
                let _ = Answer::Ended(status.0).send(stream);
            }
            is_left
        });
    }

    fn rest(&mut self) {
        if !self.lingers || Session::current().restarts.load(Ordering::Relaxed) {
            end_system_alone();
        } else if self.end.is_none() && !has_programs() {
            Session::current().registry.store_mounted();
            self.end = Some(Instant::now() + LINGERING);
        }
    }

    fn run(&mut self, server: &mut Server, request: Request, stream: Option<UnixStream>) {
        Session::current().population.lock().is_ending = false;
        let with_children = request.with_children;
        self.end = None;
        let started = if Session::current().person.get().is_some() {
            run(server, request)
        } else {
            Err(Error::Refused("the person could not log on".to_owned()))
        };
        match (started, stream) {
            (Ok(process), Some(stream)) => {
                self.waiting.insert(process, (stream, with_children));
            }
            (Ok(process), None) => self.first = Some(process),
            (Err(error), Some(mut stream)) => {
                let _ = Answer::Failed(error.to_string()).send(&mut stream);
                self.rest();
            }
            (Err(error), None) => self.failure = Some(error),
        }
    }
}

impl Host for Reception {
    fn connected(&mut self, server: &mut Server, mut stream: UnixStream) {
        match Request::receive(&stream) {
            Ok(request) => self.run(server, request, Some(stream)),
            Err(error) => {
                let _ = Answer::Failed(error.to_string()).send(&mut stream);
            }
        }
    }

    fn left(&mut self, _server: &mut Server, process: u32, raw: i32) {
        let id = Process::id_of(process);
        let status = bury(process, raw);
        let is_first_left = self
            .first
            .is_none_or(|first| Session::current().process(Process::id_of(first)).is_none());
        if is_first_left {
            self.rest();
        }
        if self.first == Some(process) {
            self.last = Some(status.0);
        }
        match self.waiting.remove(&process) {
            Some((stream, true)) => {
                self.lingering.insert(id, (stream, status));
            }
            Some((mut stream, false)) => {
                let _ = Answer::Ended(status.0).send(&mut stream);
            }
            None => {}
        }
        self.dismiss();
    }

    fn stays(&self) -> bool {
        false
    }

    fn alarm(&self) -> Option<Instant> {
        self.end
    }

    fn woken(&mut self) {
        self.end = None;
        end_system_alone();
    }
}

#[derive(Debug)]
enum Answer {
    Ended(u32),
    Failed(String),
}

impl Answer {
    fn send(&self, stream: &mut UnixStream) -> io::Result<()> {
        let (kind, bytes) = match self {
            Self::Ended(status) => (0u8, status.to_le_bytes().to_vec()),
            Self::Failed(text) => (1, text.as_bytes().to_vec()),
        };
        stream.write_all(&[kind])?;
        stream.write_all(&bytes)?;
        stream.shutdown(std::net::Shutdown::Both)
    }

    fn receive(stream: &mut UnixStream) -> io::Result<Self> {
        let mut bytes = Vec::new();
        stream.read_to_end(&mut bytes)?;
        match bytes.split_first() {
            Some((0, status)) => status
                .try_into()
                .map(|status| Self::Ended(u32::from_le_bytes(status)))
                .map_err(|_| io::ErrorKind::InvalidData.into()),
            Some((_, text)) => Ok(Self::Failed(String::from_utf8_lossy(text).into_owned())),
            None => Err(io::ErrorKind::UnexpectedEof.into()),
        }
    }
}

impl Request {
    fn send(&self, stream: &UnixStream) -> io::Result<()> {
        use rustix::net::{SendAncillaryBuffer, SendAncillaryMessage, SendFlags, sendmsg};
        let texts = [self.program.as_os_str(), self.directory.as_os_str()]
            .into_iter()
            .chain(self.arguments.iter().map(OsString::as_os_str));
        let flags = [
            (self.with_children, WITH_CHILDREN),
            (self.has_window, HAS_WINDOW),
        ];
        let flags = flags.into_iter().filter(|(is_set, _)| *is_set);
        let mut bytes = vec![flags.map(|(_, flag)| flag).sum()];
        for text in texts {
            bytes.extend((text.len() as u32).to_le_bytes());
            bytes.extend(text.as_bytes());
        }
        let files: Vec<_> = self
            .streams
            .iter()
            .chain(&self.resizes)
            .map(AsFd::as_fd)
            .collect();
        let mut space = [std::mem::MaybeUninit::uninit(); rustix::cmsg_space!(ScmRights(4))];
        let mut control = SendAncillaryBuffer::new(&mut space);
        control.push(SendAncillaryMessage::ScmRights(&files));
        let len = (bytes.len() as u32).to_le_bytes();
        sendmsg(
            stream,
            &[io::IoSlice::new(&len)],
            &mut control,
            SendFlags::NOSIGNAL,
        )?;
        let mut stream = stream;
        stream.write_all(&bytes)
    }

    fn receive(mut stream: &UnixStream) -> io::Result<Self> {
        use rustix::net::{RecvAncillaryBuffer, RecvAncillaryMessage, RecvFlags, recvmsg};
        const LEN_LIMIT: u32 = 1 << 20;
        let damaged = || io::Error::from(io::ErrorKind::InvalidData);
        let mut len = [0; 4];
        let mut space = [std::mem::MaybeUninit::uninit(); rustix::cmsg_space!(ScmRights(4))];
        let mut control = RecvAncillaryBuffer::new(&mut space);
        recvmsg(
            stream,
            &mut [io::IoSliceMut::new(&mut len)],
            &mut control,
            RecvFlags::CMSG_CLOEXEC,
        )?;
        let mut streams: Vec<OwnedFd> = control
            .drain()
            .filter_map(|message| match message {
                RecvAncillaryMessage::ScmRights(files) => Some(files),
                _ => None,
            })
            .flatten()
            .collect();
        let len = u32::from_le_bytes(len);
        if len > LEN_LIMIT {
            return Err(damaged());
        }
        let mut bytes = vec![0; len as usize];
        stream.read_exact(&mut bytes)?;
        let (flags, mut rest) = bytes.split_first().ok_or_else(damaged)?;
        let mut texts = Vec::new();
        while let Some((len, after)) = rest.split_first_chunk() {
            let (text, after) = after
                .split_at_checked(u32::from_le_bytes(*len) as usize)
                .ok_or_else(damaged)?;
            texts.push(OsString::from_vec(text.to_vec()));
            rest = after;
        }
        let mut texts = texts.into_iter();
        Ok(Self {
            program: texts.next().ok_or_else(damaged)?.into(),
            directory: texts.next().ok_or_else(damaged)?.into(),
            arguments: texts.collect(),
            with_children: flags & WITH_CHILDREN != 0,
            has_window: flags & HAS_WINDOW != 0,
            resizes: (streams.len() > STREAMS).then(|| streams.remove(STREAMS)),
            streams: streams.try_into().map_err(|_| damaged())?,
        })
    }
}

pub(crate) fn run_alone(
    place: &Place,
    subsystem: impl Fn() -> Option<Box<dyn Subsystem>>,
    request: Request,
) -> Result<u32> {
    Session::start(place, founding::prepare(place, subsystem)?)?;
    let mut server = Server::new()?;
    let _private = Private::enter();
    let mut reception = Reception::default();
    reception.run(&mut server, request, None);
    server.serve(None, &mut reception)?;
    match reception.failure {
        Some(error) => Err(error),
        None => Ok(reception.last.unwrap_or_default()),
    }
}

pub(crate) fn run_shared(
    place: &Place,
    subsystem: impl Fn() -> Option<Box<dyn Subsystem>>,
    request: &Request,
) -> Result<u32> {
    fs::create_dir_all(&place.runtime)?;
    let socket = place.runtime.join(SOCKET);
    let mut stream = match UnixStream::connect(&socket) {
        Ok(stream) => stream,
        Err(_) => found(place, &socket, subsystem, request)?,
    };
    request.send(&stream)?;
    stream.shutdown(std::net::Shutdown::Write)?;
    match Answer::receive(&mut stream)? {
        Answer::Ended(status) => Ok(status),
        Answer::Failed(reason) => Err(Error::Refused(reason)),
    }
}

fn let_go_of_streams(request: &Request, log: &Path) -> io::Result<()> {
    for file in request.streams.iter().chain(&request.resizes) {
        unsafe { libc::close(std::os::fd::AsRawFd::as_raw_fd(file)) };
    }
    let nothing = fs::File::options()
        .read(true)
        .write(true)
        .open("/dev/null")?;
    let log = fs::File::create(log)?;
    rustix::stdio::dup2_stdin(&nothing)?;
    rustix::stdio::dup2_stdout(&nothing)?;
    rustix::stdio::dup2_stderr(&log)?;
    Ok(())
}

fn found(
    place: &Place,
    socket: &Path,
    subsystem: impl Fn() -> Option<Box<dyn Subsystem>>,
    request: &Request,
) -> Result<UnixStream> {
    use rustix::fs::{FlockOperation, flock};
    let lock = fs::File::create(place.runtime.join(LOCK))?;
    flock(&lock, FlockOperation::LockExclusive).map_err(io::Error::from)?;
    if let Ok(stream) = UnixStream::connect(socket) {
        return Ok(stream);
    }
    let _ = fs::remove_file(socket);
    let listener = UnixListener::bind(socket)?;
    match unsafe { libc::fork() } {
        -1 => Err(io::Error::last_os_error().into()),
        0 => {
            drop(lock);
            if let Err(error) = let_go_of_streams(request, &place.runtime.join(LOG)) {
                tracing::warn!("failed to let go of streams: {error}");
            }
            let served = serve(place, &listener, subsystem);
            let _ = fs::remove_file(socket);
            if let Err(error) = served {
                tracing::error!("session failed: {error}");
            }
            unsafe { libc::_exit(0) }
        }
        _ => Ok(UnixStream::connect(socket)?),
    }
}

fn serve(
    place: &Place,
    listener: &UnixListener,
    subsystem: impl Fn() -> Option<Box<dyn Subsystem>>,
) -> Result<()> {
    unsafe { libc::setsid() };
    fs::write(place.runtime.join(SERVER), std::process::id().to_string())?;
    Session::start(place, founding::prepare(place, subsystem)?)?;
    let mut server = Server::new()?;
    let _private = Private::enter();
    let mut reception = Reception {
        lingers: true,
        ..Reception::default()
    };
    let (stream, _) = listener.accept()?;
    let request = Request::receive(&stream)?;
    reception.run(&mut server, request, Some(stream));
    server.serve(Some(listener), &mut reception)?;
    Ok(())
}
