use std::collections::BTreeMap;
use std::convert::Infallible;
use std::os::fd::AsRawFd;
use std::path::Path;
use std::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, Ordering};
use std::sync::{Arc, OnceLock};

use rikka_nt_abi::NtStatus;
use rikka_nt_abi::layout::peb;
use rikka_nt_abi::memory::PAGE_SIZE;
use rikka_nt_image::{FlatImage, Resources};
use rikka_nt_protection::Protection;
use rikka_nt_shared::{Condvar, Mutex, Worker, leave_files, share_files, stop_others};

use crate::assemblies::{Origin, Tested};
use crate::counter;
use crate::cpu::{User, copy_in, copy_out};
use crate::debugging::Debugged;
use crate::devices::console::Terminal;
use crate::devices::lending::LentMemory;
use crate::files::FileKind;
use crate::images::LoadedImage;
use crate::memory::{AddressSpace, Placement, Protect};
use crate::narrow::{self, Narrow};
use crate::nls::Nls;
use crate::objects::{CommitLimits, Event, HandleTable, Job, Object, Watchers};
pub(crate) use crate::parameters::Parameters;
use crate::ports::Views;
use crate::power::Wishes;
use crate::preferences::{self, preferences};
use crate::security::{Identity, Sid, Token};
use crate::session::Session;
use crate::shared_data::system_time;
use crate::thread::{NewThread, STILL_ACTIVE, Start, Thread, Threads, process_identifier};
use crate::topology::Topology;
use crate::{Error, Result, assemblies, compatibility, debugging, shielding};

const NTDLL: &str = "ntdll.dll";
const CRITICAL_SECTION_TIMEOUT: i64 = -150 * 24 * 3600 * 10_000_000;
const PLATFORM_NT: u32 = 2;

#[derive(Debug)]
pub(crate) struct Dispatchers {
    pub(crate) ntdll: u64,
    pub(crate) loader_start: u64,
    pub(crate) thread_start: u64,
    pub(crate) exception: u64,
    pub(crate) raise: u64,
    pub(crate) callback: u64,
    pub(crate) load_library: u64,
    pub(crate) find_function: u64,
    pub(crate) apc: u64,
    pub(crate) window_routines: u64,
    pub(crate) loader_block: u64,
}

impl Dispatchers {
    pub(crate) fn find(ntdll: &FlatImage, base: u64) -> Result<Self> {
        let export = |name: &'static str| -> Result<u64> {
            ntdll
                .exports()
                .and_then(|exports| exports.find(name))
                .ok()
                .flatten()
                .map(|address| base + u64::from(address))
                .ok_or(Error::Export { image: NTDLL, name })
        };
        Ok(Self {
            ntdll: base,
            loader_start: export("LdrInitializeThunk")?,
            thread_start: export("RtlUserThreadStart")?,
            exception: export("KiUserExceptionDispatcher")?,
            raise: export("KiRaiseUserExceptionDispatcher")?,
            callback: export("KiUserCallbackDispatcher")?,
            load_library: export("LdrLoadDll")?,
            find_function: export("LdrGetProcedureAddress")?,
            apc: export("KiUserApcDispatcher")?,
            window_routines: export("RtlRetrieveNtUserPfn")?,
            loader_block: export("LdrSystemDllInitBlock")?,
        })
    }
}

pub(crate) const PRIORITY_CLASS: u32 = 18;
pub(crate) const NORMAL_PRIORITY: i32 = 8;

#[derive(Debug, Default)]
pub(crate) struct Settings(Mutex<BTreeMap<u32, Vec<u8>>>);

impl Settings {
    pub(crate) fn remember(&self, class: u32, value: Vec<u8>) {
        self.0.lock().insert(class, value);
    }

    pub(crate) fn remembered(&self, class: u32) -> Option<Vec<u8>> {
        self.0.lock().get(&class).cloned()
    }

    pub(crate) fn base_priority(&self) -> i32 {
        const IDLE: u8 = 1;
        const HIGH: u8 = 3;
        const REALTIME: u8 = 4;
        const BELOW_NORMAL: u8 = 5;
        const ABOVE_NORMAL: u8 = 6;
        match self.remembered(PRIORITY_CLASS).as_deref() {
            Some([_, IDLE]) => 4,
            Some([_, BELOW_NORMAL]) => 6,
            Some([_, ABOVE_NORMAL]) => 10,
            Some([_, HIGH]) => 13,
            Some([_, REALTIME]) => 24,
            _ => NORMAL_PRIORITY,
        }
    }
}

#[derive(Debug)]
pub(crate) struct Process {
    id: u32,
    pub(crate) parent: u32,
    pub(crate) origin: u32,
    pub(crate) protection: Option<Protection>,
    is_servant: bool,
    speaks_as_kernel: AtomicBool,
    pub(crate) preferred: Option<String>,
    pub(crate) modes: String,
    pub(crate) memory: AddressSpace,
    pub(crate) lent: LentMemory,
    pub(crate) nls: Nls,
    pub(crate) handles: HandleTable,
    pub(crate) program: Arc<LoadedImage>,
    pub(crate) image_base: u64,
    pub(crate) tested: Tested,
    pub(crate) cookie: u32,
    pub(crate) threads: Threads,
    pub(crate) watchers: Watchers,
    token: Mutex<Arc<Object>>,
    jobs: Mutex<Vec<Arc<Job>>>,
    pub(crate) debugged: Debugged,
    pub(crate) commit_limits: CommitLimits,
    pub(crate) views: Views,
    pub(crate) wishes: Wishes,
    pub(crate) terminal: Option<Terminal>,
    pub(crate) console_host: AtomicU64,
    pub(crate) settings: Settings,
    pub(crate) control_routine: AtomicU64,
    pub(crate) peb: u64,
    pub(crate) narrow: Option<Narrow>,
    pub(crate) created: i64,
    ended: AtomicU64,
    exited: Event,
    exit_status: AtomicU32,
    worker: Arc<Worker>,
}

pub(crate) type KernelRoutine = fn() -> u32;

#[derive(Debug)]
pub(crate) struct Birth {
    pub(crate) program: Arc<LoadedImage>,
    pub(crate) parameters: Parameters,
    pub(crate) handles: HandleTable,
    pub(crate) parent: u32,
    pub(crate) origin: Option<u32>,
    pub(crate) protection: Option<Protection>,
    pub(crate) token: Arc<Object>,
    pub(crate) jobs: Vec<Arc<Job>>,
    pub(crate) debugged: Debugged,
    pub(crate) terminal: Option<Terminal>,
    pub(crate) is_suspended: bool,
    pub(crate) is_servant: bool,
    pub(crate) routine: Option<KernelRoutine>,
    pub(crate) answer: Option<Arc<Arrival>>,
}

#[derive(Clone, Debug)]
pub(crate) struct Born {
    pub(crate) process: Arc<Process>,
    pub(crate) thread: Arc<Thread>,
    pub(crate) parameters: u64,
}

#[derive(Debug, Default)]
pub(crate) struct Arrival {
    born: Mutex<Option<Result<Born, NtStatus>>>,
    told: Condvar,
}

impl Arrival {
    fn tell(&self, born: Result<Born, NtStatus>) {
        *self.born.lock() = Some(born);
        self.told.notify_all();
    }

    pub(crate) fn wait(&self) -> Result<Born, NtStatus> {
        const LIMIT: std::time::Duration = std::time::Duration::from_secs(30);
        let is_missing = |born: &mut Option<_>| born.is_none();
        let (mut born, _) = self
            .told
            .wait_timeout_while(self.born.lock(), LIMIT, is_missing);
        born.take().unwrap_or(Err(NtStatus::UNSUCCESSFUL))
    }
}

fn session_of(token: &Arc<Object>) -> u32 {
    token.expect::<Token>().map_or(0, Token::session)
}

fn package_flags(identity: &Identity) -> u8 {
    const PACKAGE: &str = "WIN://SYSAPPID";
    let mut flags = 0;
    if identity.claims.has(PACKAGE) {
        flags |= peb::PACKAGED;
    }
    if identity.container.is_some() {
        flags |= peb::CONTAINED;
    }
    flags
}

static CURRENT: OnceLock<Arc<Process>> = OnceLock::new();

impl Process {
    pub(crate) fn current() -> &'static Self {
        CURRENT.get().expect("user mode runs only in a process")
    }

    pub(crate) fn known() -> Option<&'static Self> {
        CURRENT.get().map(|process| &**process)
    }

    pub(crate) fn known_shared() -> Option<Arc<Self>> {
        CURRENT.get().cloned()
    }

    pub(crate) fn current_shared() -> Arc<Self> {
        CURRENT
            .get()
            .expect("user mode runs only in a process")
            .clone()
    }

    pub(crate) fn id_of(process: u32) -> u32 {
        process * 8
    }

    pub(crate) fn id(&self) -> u32 {
        self.id
    }

    pub(crate) fn host_id(&self) -> i32 {
        (self.id / 8) as i32
    }

    pub(crate) fn is_current(&self) -> bool {
        Self::known().is_some_and(|current| current.id == self.id)
    }

    pub(crate) fn suspend(&self) {
        let own = crate::thread::current_thread_id();
        let (own, others): (Vec<_>, Vec<_>) = self
            .threads
            .all()
            .into_iter()
            .partition(|thread| thread.id() == own);
        for thread in others.iter().chain(&own) {
            thread.suspend();
        }
    }

    pub(crate) fn freeze_others(&self) -> Vec<Arc<Thread>> {
        let own = crate::thread::current_thread_id();
        let mut others = self.threads.all();
        others.retain(|thread| thread.id() != own);
        for thread in &others {
            thread.freeze();
        }
        others
    }

    pub(crate) fn resume(&self) {
        for thread in self.threads.all() {
            thread.resume();
        }
    }

    pub(crate) fn speak_as_kernel(&self) {
        self.speaks_as_kernel.store(true, Ordering::Release);
    }

    pub(crate) fn speaks_as_kernel(&self) -> bool {
        self.speaks_as_kernel.load(Ordering::Acquire)
    }

    pub(crate) fn name(&self) -> String {
        self.program
            .path()
            .file_name()
            .map_or_else(String::new, |name| name.to_string_lossy().into_owned())
    }

    pub(crate) fn token(&self) -> Arc<Object> {
        self.token.lock().clone()
    }

    pub(crate) fn acting_token(&self) -> Arc<Object> {
        let thread = self.threads.current().ok();
        let impersonated = thread.and_then(|thread| thread.impersonated());
        impersonated.unwrap_or_else(|| self.token())
    }

    pub(crate) fn set_token(&self, token: Arc<Object>) {
        *self.token.lock() = token;
    }

    pub(crate) fn jobs(&self) -> Vec<Arc<Job>> {
        self.jobs.lock().clone()
    }

    pub(crate) fn join(&self, job: Arc<Job>) {
        self.jobs.lock().push(job);
    }

    pub(crate) fn terminate(&self, status: NtStatus) {
        self.post(move |process| process.exit(status));
    }

    pub(crate) fn session(&self) -> u32 {
        session_of(&self.token.lock())
    }

    pub(crate) fn is_of_person(&self) -> bool {
        self.session() != 0 && !self.is_of_system() && !self.is_servant
    }

    pub(crate) fn is_of_system(&self) -> bool {
        let token = self.token();
        token
            .expect::<Token>()
            .is_ok_and(|token| token.user() == Sid::system())
    }

    pub(crate) fn exit_status(&self) -> u32 {
        self.exit_status.load(Ordering::Acquire)
    }

    pub(crate) fn exited(&self) -> &Event {
        &self.exited
    }

    pub(crate) fn ended(&self) -> i64 {
        self.ended.load(Ordering::Acquire) as i64
    }

    pub(crate) fn read_memory(&self, from: u64, to: &mut [u8]) -> Result<(), NtStatus> {
        if self.is_current() {
            return copy_in(from, to);
        }
        let len = to.len();
        let part = |at: *mut libc::c_void| libc::iovec {
            iov_base: at,
            iov_len: len,
        };
        let (own, other) = (part(to.as_mut_ptr().cast()), part(from as *mut _));
        let id = self.host_id();
        let read = unsafe { libc::process_vm_readv(id, &raw const own, 1, &raw const other, 1, 0) };
        if read == len as isize {
            Ok(())
        } else {
            Err(NtStatus::ACCESS_VIOLATION)
        }
    }

    pub(crate) fn write_memory(&self, to: u64, bytes: &[u8]) -> Result<(), NtStatus> {
        if self.is_current() {
            return copy_out(to, bytes);
        }
        let part = |at: *mut libc::c_void| libc::iovec {
            iov_base: at,
            iov_len: bytes.len(),
        };
        let own = part(bytes.as_ptr().cast_mut().cast());
        let other = part(to as *mut _);
        let id = self.host_id();
        let written =
            unsafe { libc::process_vm_writev(id, &raw const own, 1, &raw const other, 1, 0) };
        if written == bytes.len() as isize {
            Ok(())
        } else {
            Err(NtStatus::ACCESS_VIOLATION)
        }
    }

    pub(crate) fn within<T: Send + 'static>(
        self: &Arc<Self>,
        job: impl FnOnce(&Self) -> Result<T, NtStatus> + Send + 'static,
    ) -> Result<T, NtStatus> {
        if self.is_current() {
            return job(self);
        }
        self.worker
            .run(move || job(Self::current()))
            .unwrap_or(Err(NtStatus::PROCESS_IS_TERMINATING))
    }

    pub(crate) fn post(&self, job: impl FnOnce(&'static Self) + Send + 'static) {
        self.worker.post(move || job(Self::current()));
    }

    fn note_end(&self, status: NtStatus) {
        let first = self.exit_status.compare_exchange(
            STILL_ACTIVE,
            status.0,
            Ordering::AcqRel,
            Ordering::Acquire,
        );
        if first.is_ok() {
            self.ended.store(system_time() as u64, Ordering::Release);
        }
    }

    pub(crate) fn bury(self: Arc<Self>, status: NtStatus, session: &Session) {
        self.note_end(status);
        if let Some(subsystem) = &session.subsystem {
            subsystem.process_exited(self.id);
        }
        if let Some(other) = session.processes().first() {
            other.post(move |_| {
                crate::drivers::process_ends(&self);
                self.end(status);
                self.reap();
            });
        }
    }

    pub(crate) fn reap(self: Arc<Self>) {
        self.threads.reap();
        unsafe { Arc::decrement_strong_count(Arc::as_ptr(&self)) };
    }

    pub(crate) fn end(&self, status: NtStatus) {
        self.note_end(status);
        debugging::end(self, status);
        self.worker.retire();
        let threads = self.threads.all();
        for thread in &threads {
            thread.end(NtStatus(self.exit_status()));
        }
        self.handles
            .cancel_io(|request| request.is_of_process(self.id));
        for object in self.handles.take_all() {
            if let Object::Mutant(mutant) = &*object {
                threads
                    .iter()
                    .for_each(|thread| mutant.abandon(thread.id()));
            }
            object.remove_handle();
        }
        let jobs = std::mem::take(&mut *self.jobs.lock());
        for job in jobs {
            job.leave(self);
        }
        if let Err(status) = self.exited.set() {
            tracing::warn!(%status, "failed to report the end of a process");
        }
    }

    pub(crate) fn exit(&'static self, status: NtStatus) -> ! {
        tracing::debug!(%status, id = self.host_id(), name = self.name(), "process exits");
        debugging::tell_end(self, status);
        self.watchers.retire();
        stop_others();
        let session = Session::current();
        if let Some(subsystem) = &session.subsystem {
            subsystem.process_exited(self.id);
        }
        self.note_end(status);
        crate::drivers::process_ends(self);
        self.end(status);
        session.remove(self.id);
        leave_files();
        unsafe { libc::_exit(status.0 as i32) }
    }
}

pub(crate) fn begin(birth: Birth) -> Infallible {
    let answer = birth.answer.clone();
    match prepare(birth) {
        Ok((process, thread)) => {
            if process.is_of_person() {
                crate::drivers::start_with_system();
            }
            let status = process.threads.run_first(&thread);
            drop((thread, answer));
            process.exit(status)
        }
        Err(error) => {
            tracing::error!("failed to start process: {error}");
            let status = match error {
                Error::Memory(status) => status,
                _ => NtStatus::UNSUCCESSFUL,
            };
            if let Some(answer) = answer {
                answer.tell(Err(status));
            }
            unsafe { libc::_exit(status.0 as i32) }
        }
    }
}

fn prepare(birth: Birth) -> Result<(&'static Process, Arc<Thread>)> {
    const WORKER: &str = "rikka-nt-worker";
    unsafe {
        libc::prctl(libc::PR_SET_PTRACER, libc::PR_SET_PTRACER_ANY);
        libc::prctl(libc::PR_SET_PDEATHSIG, libc::SIGKILL);
    }
    let session = Session::current();
    for (number, handle) in (0..).zip(birth.parameters.streams()) {
        if let Ok(object) = birth.handles.get(handle)
            && let Object::File(file) = &*object
            && let Ok(disk) = file.disk()
            && disk.kind() != FileKind::Terminal
        {
            use std::os::fd::AsFd;
            unsafe { libc::dup2(disk.as_fd().as_raw_fd(), number) };
        }
    }
    share_files()?;
    name_process(&birth.program);

    let memory = session.mapped.duplicate();
    let program = birth.program;
    let mut parameters = birth.parameters;
    let is_system = birth.token.expect::<Token>()?.user() == Sid::system();
    let path = session.dos_path(program.path());
    let preferred = if is_system || birth.is_servant {
        None
    } else {
        preferences::origin_of(&path, session.process(birth.parent).as_deref())
    };
    preferences::adopt(preferred.as_deref());
    if birth.parent != 0 && preferred.as_ref() == Some(&path) {
        parameters.choose_variables(preferences());
    }
    let is_narrow = narrow::is_narrow(&program);
    if is_narrow {
        memory.confine(narrow::highest_address(program.headers()));
    }
    if !program.headers().prevents_data_execution() {
        memory.let_data_run();
    }
    let mapped = program.map(&memory)?;
    let image_base = mapped.start as u64;
    let api_sets = write_api_sets(&memory, &session.api_sets)?;
    let is_first_program = birth.answer.is_none() && birth.routine.is_none() && !birth.is_servant;
    let environment = parameters.environment();
    let parameters = parameters.write(&memory)?;
    let headers = program.headers();
    let block = write_environment_block(&memory, &program, image_base, api_sets, parameters)?;
    User::new(block + peb::SESSION_ID as u64).write(session_of(&birth.token))?;
    let flags = peb::DYNAMICALLY_RELOCATED
        | shielding::block_flags(birth.protection)
        | package_flags(&birth.token.expect::<Token>()?.identity());
    User::new(block + peb::BIT_FIELD as u64).write(flags)?;
    let laid_out = unsafe { std::slice::from_raw_parts(mapped.start as *const u8, mapped.len()) };
    let resources = Resources::of(laid_out, headers);
    let tested = describe_assemblies(session, &memory, &program, resources, block)?;
    let nls = if is_system || birth.is_servant {
        Nls::of_session(session)?
    } else {
        let own = || preferences::language_of_number(resources?.language()?);
        let inherited = || session.process(birth.parent)?.nls.language_of_texts();
        Nls::of_program(session, || own().or_else(inherited))?
    };
    nls.describe(&memory, &session.volume, block)?;
    let narrow = if is_narrow {
        narrow::describe_process(&memory, block)?;
        Some(narrow::prepare(session, &memory, block)?)
    } else {
        None
    };
    let is_debugged = birth.debugged.debugger().is_some();
    for block in [Some(block), narrow.map(|narrow| narrow.peb)]
        .into_iter()
        .flatten()
    {
        User::new(block + peb::BEING_DEBUGGED as u64).write(u8::from(is_debugged))?;
    }
    let mut first = NewThread {
        start: Start {
            routine: image_base + u64::from(headers.entry_point),
            argument: block,
        },
        stack_reserve: headers.stack_reserve as usize,
        stack_commit: headers.stack_commit as usize,
        is_suspended: birth.is_suspended,
    };
    let process = Arc::new(Process {
        id: process_identifier() as u32,
        parent: birth.parent,
        origin: birth.origin.unwrap_or(process_identifier() as u32),
        protection: birth.protection,
        is_servant: birth.is_servant,
        speaks_as_kernel: AtomicBool::new(false),
        preferred,
        modes: preferences().modes.clone(),
        memory,
        lent: LentMemory::default(),
        nls,
        handles: birth.handles,
        program,
        image_base,
        tested,
        cookie: counter::value() as u32 ^ std::process::id(),
        threads: Threads::default(),
        watchers: Watchers::default(),
        token: Mutex::new(birth.token),
        jobs: Mutex::default(),
        debugged: birth.debugged,
        commit_limits: CommitLimits::default(),
        views: Views::default(),
        wishes: Wishes::default(),
        terminal: birth.terminal,
        console_host: AtomicU64::new(0),
        settings: Settings::default(),
        control_routine: AtomicU64::new(0),
        peb: block,
        narrow,
        created: system_time(),
        ended: AtomicU64::new(0),
        exited: Event::of_end(),
        exit_status: AtomicU32::new(STILL_ACTIVE),
        worker: Worker::start(WORKER)?,
    });
    CURRENT
        .set(process.clone())
        .map_err(|_| Error::AlreadyRunning)?;
    for job in birth.jobs {
        job.assign(&process)?;
    }
    if !session.admits(process.clone()) {
        unsafe { libc::_exit(0) };
    }
    if is_first_program {
        compatibility::introduce(&process, &environment)?;
    }
    if let Some(routine) = birth.routine {
        first.start.routine = crate::cpu::kernel_routine(routine)?;
    }
    let thread = process.threads.enlist(first)?;
    thread.mark_initial()?;
    if let Some(answer) = birth.answer {
        answer.tell(Ok(Born {
            process,
            thread: thread.clone(),
            parameters,
        }));
    }
    Ok((Process::current(), thread))
}

fn name_process(program: &LoadedImage) {
    use std::os::unix::ffi::OsStrExt;
    let name = program.path().file_name().unwrap_or_default();
    if let Ok(name) = std::ffi::CString::new(name.as_bytes()) {
        unsafe { libc::prctl(libc::PR_SET_NAME, name.as_ptr()) };
    }
}

fn write_api_sets(memory: &AddressSpace, contents: &[u8]) -> Result<u64> {
    let range = memory.allocate(contents.len(), Placement::ANYWHERE, Protect::READ_WRITE)?;
    copy_out(range.start as u64, contents)?;
    memory.protect(range.start, range.len(), Protect::READ_ONLY)?;
    Ok(range.start as u64)
}

fn describe_assemblies(
    session: &Session,
    memory: &AddressSpace,
    program: &LoadedImage,
    resources: Option<Resources<'_>>,
    block: u64,
) -> Result<Tested> {
    let machine = program.machine_of_process();
    if let Some(context) = session.default_contexts.get(machine, &session.volume) {
        let address = assemblies::publish(memory, &context)?;
        User::new(block + peb::DEFAULT_ACTIVATION_CONTEXT as u64).write(address)?;
    }
    let failed = |source| Error::Assembly {
        path: program.path().to_owned(),
        source,
    };
    let shown = session.dos_path(program.path());
    let place = session.volume.layers().actual(program.path());
    let beside = |extension: &str| {
        let mut path = place.as_os_str().to_owned();
        path.push(extension);
        std::fs::read(path)
    };
    let inside = resources.and_then(|resources| resources.find(assemblies::MANIFEST_KIND, None));
    let (text, path) = match (inside, beside(".manifest")) {
        (Some(text), _) => (text.to_vec(), shown.clone()),
        (None, Ok(text)) => (text, format!("{shown}.manifest")),
        (None, Err(_)) => return Ok(Tested::default()),
    };
    let shown_directory = shown.rfind('\\').map_or("", |at| &shown[..=at]);
    let directory = place.parent().unwrap_or(Path::new("/"));
    let probed_folders = beside(".config").map_or_else(
        |_| Vec::new(),
        |text| assemblies::probed_folders(&String::from_utf8_lossy(&text)),
    );
    let origin = Origin {
        manifest_path: &path,
        directory,
        shown_directory,
        probed_folders: &probed_folders,
    };
    let manifest = assemblies::read_manifest(&text).map_err(failed)?;
    let context =
        assemblies::context_for(&manifest, origin, machine, &session.volume).map_err(failed)?;
    let address = assemblies::publish(memory, &context)?;
    User::new(block + peb::ACTIVATION_CONTEXT as u64).write(address)?;
    Ok(manifest.tested())
}

fn write_environment_block(
    memory: &AddressSpace,
    program: &LoadedImage,
    image: u64,
    api_sets: u64,
    process_parameters: u64,
) -> Result<u64> {
    let headers = program.headers();
    let len = if narrow::is_narrow(program) {
        PAGE_SIZE + narrow::PEB_OFFSET as usize
    } else {
        PAGE_SIZE
    };
    let range = memory.allocate(len, Placement::ANYWHERE, Protect::READ_WRITE)?;
    let base = range.start as u64;
    let word = |offset: usize, value: u64| User::new(base + offset as u64).write(value);
    let half = |offset: usize, value: u32| User::new(base + offset as u64).write(value);
    let short = |offset: usize, value: u16| User::new(base + offset as u64).write(value);
    let topology = Topology::current();

    word(peb::MUTANT, u64::MAX)?;
    word(peb::IMAGE_BASE, image)?;
    word(peb::PROCESS_PARAMETERS, process_parameters)?;
    word(peb::API_SET_MAP, api_sets)?;
    half(peb::PROCESSOR_COUNT, topology.processor_count())?;
    word(
        peb::CRITICAL_SECTION_TIMEOUT,
        CRITICAL_SECTION_TIMEOUT as u64,
    )?;
    word(peb::HEAP_SEGMENT_RESERVE, 0x10_0000)?;
    word(peb::HEAP_SEGMENT_COMMIT, 0x2000)?;
    word(peb::HEAP_DECOMMIT_TOTAL_FREE, 0x1_0000)?;
    word(peb::HEAP_DECOMMIT_FREE_BLOCK, 0x1000)?;
    half(
        peb::HEAP_MAXIMUM_COUNT,
        ((PAGE_SIZE - peb::LEN.next_multiple_of(16)) / size_of::<u64>()) as u32,
    )?;
    word(peb::HEAP_LIST, base + peb::LEN.next_multiple_of(16) as u64)?;
    half(peb::OS_MAJOR_VERSION, 10)?;
    half(peb::OS_MINOR_VERSION, 0)?;
    short(peb::OS_BUILD, Session::current().build)?;
    half(peb::OS_PLATFORM, PLATFORM_NT)?;
    half(peb::SUBSYSTEM, u32::from(headers.subsystem.code()))?;
    half(
        peb::SUBSYSTEM_MAJOR_VERSION,
        u32::from(headers.subsystem_version.0),
    )?;
    half(
        peb::SUBSYSTEM_MINOR_VERSION,
        u32::from(headers.subsystem_version.1),
    )?;
    word(peb::ACTIVE_AFFINITY, topology.processors())?;
    word(peb::MINIMUM_STACK_COMMIT, 0)?;
    Ok(base)
}
