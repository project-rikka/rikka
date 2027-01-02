use std::collections::VecDeque;
use std::fs;
use std::os::unix::fs::MetadataExt as _;
use std::path::Path;
use std::sync::Arc;
use std::time::Duration;

use rikka_nt_abi::layout::{narrow_peb, peb};
use rikka_nt_abi::{Guid, NtStatus};
use rikka_nt_quirks::{quirks, table};
use rikka_nt_shared::{Condvar, Mutex, OnceLock, Private, leave_files};

use crate::cpu::User;
use crate::memory::{Placement, Protect};
use crate::objects::Section;
use crate::process::Process;
use crate::session::{Session, run_for_person};
use crate::user_calls::{Library, UserCalls};

pub(crate) const FOUND_LEN: usize = 0x1c8;
const LIMIT: Duration = Duration::from_secs(5);

const LIBRARY: &str = "apphelp.dll";
const DATABASE: &str = "Windows\\apppatch\\sysmain.sdb";
const LAYERS_VARIABLE: &str = "__COMPAT_LAYER";
const FLAGS: &str = "Software\\Microsoft\\Windows NT\\CurrentVersion\\AppCompatFlags";
const ANSWERS: &str = "\\REGISTRY\\MACHINE\\SYSTEM\\CurrentControlSet\\Control\\Session Manager\\\
                       AppCompatCache\\Rikka";
const BINARY: u32 = 3;

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Fixes {
    pub(crate) found: Vec<u8>,
    shims: Vec<u8>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Stamp([u64; Self::WORDS]);

impl Stamp {
    const WORDS: usize = 3;
    const LEN: usize = Self::WORDS * size_of::<u64>();

    fn of(session: &Session, program: &Path) -> Option<Self> {
        let file = session.volume.layers().actual(program).metadata().ok()?;
        let database = session.volume.place(DATABASE).metadata().ok()?;
        let changed = |file: &std::fs::Metadata| {
            (file.mtime() as u64).rotate_left(32) ^ file.mtime_nsec() as u64
        };
        Some(Self([changed(&file), file.len(), changed(&database)]))
    }

    fn to_bytes(self) -> Vec<u8> {
        self.0.iter().flat_map(|word| word.to_le_bytes()).collect()
    }
}

type Answer = Result<Option<Fixes>, NtStatus>;

#[derive(Debug)]
struct Question {
    path: String,
    machine: u16,
    introduction: Vec<u8>,
    layers: String,
    answer: Mutex<Option<Answer>>,
    is_answered: Condvar,
}

impl Question {
    fn answer(&self, answer: Answer) {
        *self.answer.lock() = Some(answer);
        self.is_answered.notify_all();
    }

    fn wait(&self) -> Answer {
        let answer = self.answer.lock();
        let is_open = |answer: &mut Option<Answer>| answer.is_none();
        let (answer, _) = self.is_answered.wait_timeout_while(answer, LIMIT, is_open);
        answer.clone().unwrap_or(Err(NtStatus::TIMEOUT))
    }
}

#[derive(Debug, Default)]
pub(crate) struct Compatibility {
    questions: Mutex<VecDeque<Arc<Question>>>,
    quirks: OnceLock<Result<Quirks, NtStatus>>,
}

#[derive(Debug)]
struct Quirks {
    table: Section,
    len: usize,
}

impl Quirks {
    fn read(session: &Session) -> Result<Self, NtStatus> {
        let _private = Private::enter();
        let database = fs::read(session.volume.place(DATABASE)).map_err(|error| {
            tracing::error!(%error, "failed to read {DATABASE}");
            NtStatus::NOT_FOUND
        })?;
        let quirks = quirks(&database).ok_or(NtStatus::INVALID_IMAGE_FORMAT)?;
        let table = table(quirks);
        let _shared = Private::leave();
        Ok(Self {
            table: Section::holding(&table)?,
            len: table.len(),
        })
    }
}

impl Compatibility {
    pub(crate) fn map_quirks(&self) -> Result<u64, NtStatus> {
        let quirks = self.quirks.get_or_init(|| {
            Quirks::read(Session::current()).inspect_err(|status| {
                tracing::error!(%status, "failed to lay out quirks");
            })
        });
        let quirks = quirks.as_ref().map_err(|status| *status)?;
        let memory = &Process::current().memory;
        let (anywhere, own) = (Placement::ANYWHERE, Protect::WRITE_COPY);
        let mapped = quirks.table.map(memory, anywhere, 0, quirks.len, own)?;
        Ok(mapped.start as u64)
    }

    pub(crate) fn fixes_for(&self, process: &Process, environment: &str) -> Option<Fixes> {
        let session = Session::current();
        let program = process.program.path();
        let windows = session.volume.resolve("Windows");
        if program.starts_with(windows) {
            return None;
        }
        let path = session.dos_path(program);
        let layers = match layers_in(environment) {
            "" => process.modes.as_str(),
            layers => layers,
        };
        let is_chosen = !layers.is_empty() || is_chosen(session, &path);
        let stamp = Stamp::of(session, program).filter(|_| !is_chosen);
        if let Some(known) = stamp.and_then(|stamp| recall(session, &path, stamp)) {
            return known;
        }
        let _shared = Private::leave();
        let question = Arc::new(Question {
            path: path.clone(),
            machine: process.program.machine_of_process().code(),
            introduction: introduction(process),
            layers: layers.to_owned(),
            answer: Mutex::default(),
            is_answered: Condvar::default(),
        });
        self.questions.lock().push_back(question.clone());
        let answer = run_for_person(answer_next).and_then(|()| question.wait());
        let answer = answer
            .inspect_err(|status| {
                tracing::warn!(path, %status, "failed to look for compatibility fixes");
            })
            .ok()?;
        if let Some(stamp) = stamp {
            keep(session, &path, stamp, answer.as_ref());
        }
        answer
    }
}

fn layers_in(environment: &str) -> &str {
    environment
        .split('\0')
        .filter_map(|line| line.split_once('='))
        .find(|(name, _)| name.eq_ignore_ascii_case(LAYERS_VARIABLE))
        .map_or("", |(_, layers)| layers.trim())
}

fn is_chosen(session: &Session, path: &str) -> bool {
    let name = path.rsplit('\\').next().unwrap_or(path);
    let machine = "\\REGISTRY\\MACHINE".to_owned();
    let person = session.person.get();
    let person = person.map(|person| format!("\\REGISTRY\\USER\\{}", person.to_text()));
    [Some(machine), person].into_iter().flatten().any(|root| {
        let flags = format!("{root}\\{FLAGS}");
        let layers = session.registry.open(None, &format!("{flags}\\Layers"));
        layers.is_ok_and(|layers| layers.value(path).is_some())
            || session
                .registry
                .open(None, &format!("{flags}\\Custom\\{name}"))
                .is_ok()
    })
}

fn recall(session: &Session, path: &str, stamp: Stamp) -> Option<Option<Fixes>> {
    let answers = session.registry.open(None, ANSWERS).ok()?;
    let kept = answers.value(path)?.data;
    let rest = kept.strip_prefix(stamp.to_bytes().as_slice())?;
    Some(
        rest.split_at_checked(FOUND_LEN)
            .map(|(found, shims)| Fixes {
                found: found.to_vec(),
                shims: shims.to_vec(),
            }),
    )
}

fn keep(session: &Session, path: &str, stamp: Stamp, fixes: Option<&Fixes>) {
    let mut data = Vec::with_capacity(Stamp::LEN + FOUND_LEN);
    data.extend(stamp.to_bytes());
    if let Some(fixes) = fixes {
        data.extend(&fixes.found);
        data.extend(&fixes.shims);
    }
    let kept = session.registry.ensure(ANSWERS).and_then(|answers| {
        session
            .registry
            .set_value(&answers, path.to_owned(), BINARY, data)
    });
    if let Err(status) = kept {
        tracing::warn!(%status, "failed to keep compatibility fixes");
    }
}

fn answer_next() -> u32 {
    let session = Session::current();
    let question = session.compatibility.questions.lock().pop_front();
    let Some(question) = question else {
        return 0;
    };
    let answer = look_up(&question);
    let _shared = Private::leave();
    question.answer(answer.clone());
    leave_files();
    0
}

fn look_up(question: &Question) -> Result<Option<Fixes>, NtStatus> {
    let calls = UserCalls::new()?;
    let library = calls.load(LIBRARY)?;
    let machine = u64::from(question.machine);
    let database = calls.call(library, "SdbInitDatabaseEx", &[0, 0, machine])?;
    if database == 0 {
        return Err(NtStatus::NOT_FOUND);
    }
    let path = calls.text(&question.path)?;
    let environment = if question.layers.is_empty() {
        0
    } else {
        calls.text(&format!("{LAYERS_VARIABLE}={}\0", question.layers))?
    };
    let found = calls.space(FOUND_LEN)?;
    let arguments = [database, path, 0, environment, 0, found];
    let is_found = calls.call(library, "SdbGetMatchingExe", &arguments)? as u32 != 0;
    let fixes = if is_found {
        let shims = shims_of(&calls, library, question, found)?;
        let found = User::new(found).read_all(FOUND_LEN)?;
        Some(Fixes { found, shims })
    } else {
        None
    };
    calls.call(library, "SdbReleaseDatabase", &[database])?;
    Ok(fixes)
}

fn introduction(process: &Process) -> Vec<u8> {
    const LEN: usize = 0x11c0;
    const LEN_AT: usize = 0x208;
    const MAGIC: u32 = 0xac0d_edab;
    const MACHINE_AT: usize = 0x214;
    const IMAGE_LEN_AT: usize = 0x1144;
    const SOURCES_AT: [usize; 2] = [0x7e0, 0x830];
    const HEADERS: u8 = 1;
    const MANIFEST: u8 = 2;
    const HAS_CONTEXT_AT: usize = 0x7e8;
    const VERSION_AT: usize = 0x7f8;
    const PLATFORM_AT: usize = 0x800;
    const PLATFORM: u32 = 3;
    const EDITION_AT: usize = 0x810;
    const EDITION_OF_HEADERS_AT: usize = 0x820;
    const KNOWS_THIS_ONE_AT: usize = 0x114c;
    const HAS_MANIFEST_AT: usize = 0x1154;
    const EDITIONS: [((u16, u16), Guid); 5] = [
        ((6, 0), Guid::new("e2011457-1546-43c5-a5fe-008deee3d3f0")),
        ((6, 1), Guid::new("35138b9a-5d96-4fbd-8e2d-a2440225f93a")),
        ((6, 2), Guid::new("4a2f28e3-53b9-4441-ba9c-d69d4a4a6e38")),
        ((6, 3), Guid::new("1f676c76-80e1-4239-95bb-83d0f6d0da78")),
        ((10, 0), Guid::new("8e0f7a12-bfb3-4fe8-b9a5-48fd50a15a9a")),
    ];
    let image = &process.program;
    let headers = image.headers();
    let newest = |limit: (u16, u16)| {
        let mut known = EDITIONS.iter().rev();
        let newest = known.find(|(version, _)| *version <= limit);
        newest.unwrap_or(&EDITIONS[0])
    };
    let of_headers = newest(headers.subsystem_version);
    let of_manifest = process.tested.system.map(newest);
    let (version, edition) = of_manifest.unwrap_or(of_headers);
    let knows_this_one = of_manifest == EDITIONS.last();
    let sources = match of_manifest {
        Some(_) => HEADERS | MANIFEST,
        None => HEADERS,
    };
    let version = u64::from(version.0) << 48 | u64::from(version.1) << 32;
    let mut bytes = vec![0; LEN];
    let mut put = |at: usize, value: &[u8]| bytes[at..at + value.len()].copy_from_slice(value);
    put(LEN_AT, &(LEN as u32).to_le_bytes());
    put(LEN_AT + size_of::<u32>(), &MAGIC.to_le_bytes());
    put(MACHINE_AT, &image.machine_of_process().code().to_le_bytes());
    put(IMAGE_LEN_AT, &headers.image_size.to_le_bytes());
    for at in SOURCES_AT {
        put(at, &[sources]);
    }
    put(HAS_CONTEXT_AT, &[1]);
    put(VERSION_AT, &version.to_le_bytes());
    put(PLATFORM_AT, &PLATFORM.to_le_bytes());
    put(EDITION_AT, &edition.0);
    put(EDITION_OF_HEADERS_AT, &of_headers.1.0);
    put(KNOWS_THIS_ONE_AT, &[knows_this_one.into()]);
    put(HAS_MANIFEST_AT, &[of_manifest.is_some().into()]);
    bytes
}

fn shims_of(
    calls: &UserCalls,
    library: Library,
    question: &Question,
    found: u64,
) -> Result<Vec<u8>, NtStatus> {
    const FOUND_AT: u64 = 0x218;
    let introduction = &question.introduction;
    let head = allocate(calls, introduction.len())?;
    User::new(head).write_all(introduction)?;
    User::new(head + FOUND_AT).write_all(&User::<u8>::new(found).read_all(FOUND_LEN)?)?;
    let found = calls.words(&[found])?;
    let found_len = calls.words(&[FOUND_LEN as u64])?;
    let shims = calls.words(&[head])?;
    let len = calls.words(&[introduction.len() as u64])?;
    let machine = u64::from(question.machine);
    let arguments = [machine, 0, found, found_len, shims, len];
    calls.call(library, "ApphelpCreateAppcompatData", &arguments)?;
    let len = User::<u32>::new(len).read()?;
    let shims = User::<u64>::new(shims).read()?;
    User::new(shims).read_all(len as usize)
}

fn allocate(calls: &UserCalls, len: usize) -> Result<u64, NtStatus> {
    const ZEROED: u64 = 8;
    let heap = User::<u64>::new(Process::current().peb + peb::PROCESS_HEAP as u64).read()?;
    let library = calls.load("ntdll.dll")?;
    let at = calls.call(library, "RtlAllocateHeap", &[heap, ZEROED, len as u64])?;
    if at == 0 {
        return Err(NtStatus::NO_MEMORY);
    }
    Ok(at)
}

pub(crate) fn introduce(process: &Process, environment: &str) -> Result<(), NtStatus> {
    let compatibility = &Session::current().compatibility;
    let fixes = compatibility.fixes_for(process, environment);
    let shims = fixes.map_or_else(|| introduction(process), |fixes| fixes.shims);
    let memory = &process.memory;
    let range = memory.allocate(shims.len(), Placement::ANYWHERE, Protect::READ_WRITE)?;
    let at = range.start as u64;
    User::new(at).write_all(&shims)?;
    User::new(process.peb + peb::SHIMS as u64).write(at)?;
    if let Some(narrow) = process.narrow {
        User::new(narrow.peb + narrow_peb::SHIMS as u64).write(at as u32)?;
    }
    Ok(())
}
