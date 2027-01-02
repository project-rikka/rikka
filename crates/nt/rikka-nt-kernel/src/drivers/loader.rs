use std::collections::{BTreeMap, HashMap};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use rikka_nt_abi::NtStatus;
use rikka_nt_image::{Directory, FlatImage, Image, Machine as Architecture};
use rikka_nt_machine::{Machine, Refusal};
use rikka_nt_ring0_abi::{Flat, Loading, LoadingKind, OrderKind, PAGE_LEN, Part};

use super::device::bytes_of;
use super::host::failed;
use super::service::Service;
use super::{Module, Stamp, current, library, sockets};
use crate::devices::fill_random;
use crate::process::Process;
use crate::session::Session;
use crate::signatures;
use crate::text::to_utf16_bytes;

const KERNEL_LIBRARIES: [&str; 2] = ["ntoskrnl.exe", "hal.dll"];
const BY_NUMBER: u64 = 1 << 63;
const ENTRY_POINT_NOT_FOUND: NtStatus = NtStatus(0xc000_0263);
const ALREADY_LOADED: NtStatus = NtStatus(0xc000_010e);
const INVALID_IMAGE_FORMAT: NtStatus = NtStatus(0xc000_007b);
const PREPARES_LIBRARY: &str = "DllInitialize";
const FILTER_REGISTRAR: &str = "FltRegisterFilter";

#[derive(Debug)]
struct Loaded {
    object: u64,
    base: u64,
    thunks: Option<Thunks>,
}

type Exports = Arc<HashMap<String, u64>>;

#[derive(Debug, Default)]
struct Known {
    drivers: BTreeMap<String, Option<Loaded>>,
    libraries: BTreeMap<String, Exports>,
    unprepared: Vec<Preparation>,
}

#[derive(Debug)]
pub(super) struct Loader {
    machine: Arc<Machine>,
    known: Mutex<Known>,
    one_at_a_time: Mutex<()>,
}

pub(super) fn damaged(error: rikka_nt_image::Error) -> NtStatus {
    tracing::warn!("driver is damaged: {error}");
    INVALID_IMAGE_FORMAT
}

pub(super) fn word(bytes: &[u8], at: usize) -> Result<u64, NtStatus> {
    let found = bytes.get(at..).and_then(<[u8]>::first_chunk);
    let found = found.ok_or(INVALID_IMAGE_FORMAT)?;
    Ok(u64::from_le_bytes(*found))
}

fn text(bytes: &[u8], at: usize) -> Result<&str, NtStatus> {
    let rest = bytes.get(at..).ok_or(INVALID_IMAGE_FORMAT)?;
    let len = rest.iter().position(|&byte| byte == 0);
    let found = &rest[..len.ok_or(INVALID_IMAGE_FORMAT)?];
    std::str::from_utf8(found).map_err(|_| INVALID_IMAGE_FORMAT)
}

struct Import {
    library: String,
    name: String,
    place: u32,
}

impl Import {
    const EXTENSIONS: &str = "ext-ms-";

    fn is_optional(&self) -> bool {
        self.library.starts_with(Self::EXTENSIONS)
    }

    fn host(&self) -> Option<String> {
        const OF_KERNEL: &str = "ext-ms-win-ntos-";
        let set = self.library.strip_prefix(OF_KERNEL)?;
        let (name, _) = set.split_once("-l")?;
        let library = format!("{name}.sys");
        let volume = &Session::current().volume;
        let path = volume.resolve(&format!("Windows\\System32\\drivers\\{library}"));
        volume.layers().actual(&path).is_file().then_some(library)
    }
}

#[derive(Debug)]
struct Preparation {
    base: u64,
    len: u64,
    stem: String,
    path: String,
    entry: u64,
    start: u64,
}

impl Preparation {
    fn brought(&self) -> Brought {
        Brought {
            parts: Vec::new(),
            stamp: Stamp::default(),
            base: self.base,
            len: self.len,
            thunks: None,
        }
    }
}

struct Brought {
    parts: Vec<Part>,
    stamp: Stamp,
    base: u64,
    len: u64,
    thunks: Option<Thunks>,
}

#[derive(Clone, Copy, Debug)]
struct Thunks {
    address: u64,
    len: u64,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Role {
    Driver,
    Library,
}

impl Role {
    fn is_traced(self) -> bool {
        use tracing::Level;
        match self {
            Self::Driver => {
                tracing::enabled!(target: "rikka_nt::ring0::calls", Level::TRACE)
            }
            Self::Library => {
                tracing::enabled!(target: "rikka_nt::ring0::library_calls", Level::TRACE)
            }
        }
    }
}

fn imports(image: &FlatImage) -> Result<Vec<Import>, NtStatus> {
    const HINT_LEN: usize = 2;
    let bytes = image.bytes();
    let mut found = Vec::new();
    let libraries = image.imported_libraries();
    for library in libraries.map_err(|_| INVALID_IMAGE_FORMAT)? {
        let name_of_library = library.name.to_ascii_lowercase();
        for index in 0.. {
            let entry = word(bytes, (library.functions + index * 8) as usize)?;
            if entry == 0 {
                break;
            }
            let name = if entry & BY_NUMBER != 0 {
                format!("#{}", entry as u16)
            } else {
                text(bytes, entry as usize + HINT_LEN)?.to_owned()
            };
            found.push(Import {
                library: name_of_library.clone(),
                name,
                place: library.places + index * 8,
            });
        }
    }
    Ok(found)
}

fn set_cookie(image: &mut FlatImage, base: u64) -> Result<(), NtStatus> {
    const COOKIE_AT: usize = 0x58;
    const COOKIE_BITS: u64 = 0xffff_ffff_ffff;
    let Some((config, len)) = image.headers().directory(Directory::LoadConfig) else {
        return Ok(());
    };
    if (len as usize) < COOKIE_AT + size_of::<u64>() {
        return Ok(());
    }
    let place = word(image.bytes(), config as usize + COOKIE_AT)?;
    let Some(place) = place.checked_sub(base) else {
        return Ok(());
    };
    let mut cookie = [0; size_of::<u64>()];
    fill_random(&mut cookie)?;
    let cookie = u64::from_le_bytes(cookie) & COOKIE_BITS;
    image
        .patch(place as u32, &cookie.to_le_bytes())
        .map_err(damaged)
}

pub(super) fn exports(image: &FlatImage, base: u64) -> Result<HashMap<String, u64>, NtStatus> {
    let mut found = HashMap::new();
    if image.headers().directory(Directory::Export).is_none() {
        return Ok(found);
    }
    for export in image.exports().map_err(damaged)?.iter() {
        let export = export.map_err(damaged)?;
        let name = String::from_utf8_lossy(export.name).into_owned();
        found.insert(name, base + u64::from(export.address));
    }
    Ok(found)
}

fn parts(image: &FlatImage, base: u64) -> Vec<Part> {
    let headers = image.headers();
    let first = Part {
        address: base,
        len: u64::from(headers.headers_size).next_multiple_of(PAGE_LEN),
        ..Part::default()
    };
    let sections = headers.sections.iter().map(|section| Part {
        address: base + u64::from(section.address),
        len: section.mapped_size().into(),
        writes: section.protection.write.into(),
        executes: section.protection.execute.into(),
    });
    let parts = std::iter::once(first).chain(sections);
    parts.filter(|part| part.len != 0).collect()
}

fn stamp_of(image: &FlatImage) -> Stamp {
    let headers = image.headers();
    Stamp {
        checksum: headers.checksum,
        time: headers.timestamp,
        preferred_base: headers.preferred_base,
    }
}

pub(super) fn is_variable(name: &str) -> bool {
    const SUFFIXES: [&str; 3] = ["Type", "Address", "Table"];
    const NAMES: [&str; 17] = [
        "FsRtlLegalAnsiCharacterArray",
        "SeSystemDefaultSd",
        "KdDebuggerEnabled",
        "KdDebuggerNotPresent",
        "KeNumberProcessors",
        "InitSafeBootMode",
        "NtBuildGUID",
        "NtBuildLab",
        "NtBuildNumber",
        "NtGlobalFlag",
        "PsInitialSystemProcess",
        "PsLoadedModuleList",
        "PsLoadedModuleResource",
        "SeExports",
        "MmBadPointer",
        "MmSystemRangeStart",
        "KiBugCheckData",
    ];
    const MISTAKEN: [&str; 7] = [
        "ExGetFirmwareType",
        "ObGetObjectType",
        "ObCreateObjectType",
        "SeTokenType",
        "MmGetPhysicalAddress",
        "MmAllocateMappingAddress",
        "MmFreeMappingAddress",
    ];
    let has_suffix = SUFFIXES.iter().any(|suffix| name.ends_with(suffix));
    NAMES.contains(&name)
        || name.starts_with("__")
        || has_suffix && !MISTAKEN.contains(&name) && !name.starts_with("Rtl")
}

pub(super) fn installed(name: &str) -> Result<PathBuf, NtStatus> {
    let volume = &Session::current().volume;
    ["drivers\\", ""]
        .map(|folder| volume.resolve(&format!("Windows\\System32\\{folder}{name}")))
        .into_iter()
        .map(|path| volume.layers().actual(&path).into_owned())
        .find(|path| path.is_file())
        .ok_or_else(|| {
            tracing::warn!(name, "library of a driver is missing");
            NtStatus::OBJECT_NAME_NOT_FOUND
        })
}

pub(super) fn read(path: &Path) -> Result<Vec<u8>, NtStatus> {
    fs::read(path).map_err(|error| {
        tracing::warn!("failed to read {}: {error}", path.display());
        NtStatus::OBJECT_NAME_NOT_FOUND
    })
}

fn path_in_windows(path: &Path) -> String {
    format!("\\??\\{}", Session::current().dos_path(path))
}

#[derive(Default)]
struct Told(Vec<u8>);

impl Told {
    fn place(&mut self, at: u64, bytes: &[u8]) -> [u64; 2] {
        self.0.resize(self.0.len().next_multiple_of(16), 0);
        let place = at + self.0.len() as u64;
        self.0.extend(bytes);
        [place, bytes.len() as u64]
    }
}

impl Loader {
    pub(super) fn new(machine: Arc<Machine>) -> Self {
        Self {
            machine,
            known: Mutex::default(),
            one_at_a_time: Mutex::default(),
        }
    }

    fn known(&self) -> MutexGuard<'_, Known> {
        self.known.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn order(&self, kind: OrderKind, argument: u64) -> Result<u64, NtStatus> {
        let done = self.machine.order(kind, [argument, 0, 0]).map_err(failed)?;
        done.map_err(|Refusal(status)| NtStatus(status))
    }

    fn release(&self, address: u64) {
        if let Err(status) = self.order(OrderKind::Release, address) {
            tracing::warn!(%status, "failed to free memory of a driver");
        }
    }

    fn library(&self, name: &str) -> Result<Exports, NtStatus> {
        if let Some(library) = self.known().libraries.get(name) {
            return Ok(library.clone());
        }
        self.load_library(name).inspect_err(|_| {
            self.known().libraries.remove(name);
        })
    }

    fn publish(&self, name: &str, exports: HashMap<String, u64>) -> Exports {
        let exports = Arc::new(exports);
        let libraries = &mut self.known().libraries;
        libraries.insert(name.to_owned(), exports.clone());
        exports
    }

    fn load_library(&self, name: &str) -> Result<Exports, NtStatus> {
        let path = installed(name)?;
        if name == library::FILE {
            return self.load_kernel_library(name, &path);
        }
        let (mut image, base) = self.lay_out(&read(&path)?)?;
        let exports = self.publish(name, exports(&image, base)?);
        let entry = exports.get(PREPARES_LIBRARY).copied().unwrap_or(0);
        let brought = self.finish(&mut image, base, &path, Role::Library)?;
        let stem = name.rsplit_once('.').map_or(name, |(stem, _)| stem);
        let path = path_in_windows(&path);
        self.start(&brought, stem, &path, 0, LoadingKind::Library)?;
        let start = match image.headers().entry_point {
            address if address != 0 && Service::starts_with_windows(stem) => {
                base + u64::from(address)
            }
            _ => 0,
        };
        if entry != 0 || start != 0 {
            self.known().unprepared.push(Preparation {
                base,
                len: brought.len,
                stem: stem.to_owned(),
                path,
                entry,
                start,
            });
        }
        Ok(exports)
    }

    fn offer_sockets(&self, registrar: u64) -> Result<(), NtStatus> {
        let routines = sockets::ROUTINES.map(|name| self.machine.export(name));
        let [Some(attach), Some(detach)] = routines else {
            return Err(ENTRY_POINT_NOT_FOUND);
        };
        let (mut image, base) = self.lay_out(&read(&installed(sockets::FILE)?)?)?;
        self.place(&mut image, base, |image| {
            sockets::lead_to_kernel(image, [attach, detach], registrar)
        })?;
        let brought = Brought {
            parts: parts(&image, base),
            stamp: stamp_of(&image),
            base,
            len: image.bytes().len() as u64,
            thunks: None,
        };
        let kind = LoadingKind::Library;
        self.start(&brought, sockets::FILE, sockets::PATH, 0, kind)?;
        let place = base + u64::from(image.headers().entry_point);
        self.order(OrderKind::OfferSockets, place).map(drop)
    }

    fn prepare_libraries(&self) -> Result<(), NtStatus> {
        const NETWORK: &str = "netio";
        const REGISTRAR: &str = "NmrRegisterProvider";
        let mut unprepared = std::mem::take(&mut self.known().unprepared);
        for library in unprepared.iter().filter(|library| library.entry != 0) {
            let Preparation {
                stem, path, entry, ..
            } = library;
            tracing::debug!(stem, "library prepared");
            let brought = library.brought();
            self.start(&brought, stem, path, *entry, LoadingKind::Preparation)?;
            if stem == NETWORK {
                let exports = self.library(&format!("{NETWORK}.sys"))?;
                let registrar = exports.get(REGISTRAR).copied();
                self.offer_sockets(registrar.ok_or(ENTRY_POINT_NOT_FOUND)?)?;
            }
        }
        unprepared.retain(|library| library.start != 0);
        unprepared.sort_by_cached_key(|library| Service::turn(&library.stem));
        for library in unprepared {
            let Preparation {
                stem, path, start, ..
            } = &library;
            let object = format!("\\Driver\\{stem}");
            let brought = library.brought();
            let started = self.start(&brought, &object, path, *start, LoadingKind::Service);
            if let Err(status) = started {
                tracing::warn!(stem, %status, "library did not start");
            }
        }
        Ok(())
    }

    fn place_letters(&self) -> Result<(), NtStatus> {
        const HEAD_LEN: usize = 48;
        const ALIGNMENT: usize = 8;
        let files = Process::current()
            .nls
            .files_of_letters(&Session::current().volume)?;
        let files = files.map(|path| read(&path));
        let mut told = Vec::new();
        let mut letters = Vec::new();
        for file in files {
            let file = file?;
            told.extend([(HEAD_LEN + letters.len()) as u64, file.len() as u64]);
            letters.extend(file);
            letters.resize(letters.len().next_multiple_of(ALIGNMENT), 0);
        }
        let place = self
            .machine
            .take(HEAD_LEN + letters.len())
            .map_err(failed)?;
        for at in told.iter_mut().step_by(2) {
            *at += place;
        }
        let mut told = bytes_of(&told);
        told.extend(letters);
        self.machine.write(place, &told).map_err(failed)?;
        self.order(OrderKind::PlaceLetters, place).map(drop)
    }

    fn load_kernel_library(&self, name: &str, path: &Path) -> Result<Exports, NtStatus> {
        self.place_letters()?;
        let (mut image, base) = self.lay_out(&read(path)?)?;
        let preferred = image.headers().preferred_base;
        library::prepare(&mut image, preferred).inspect_err(|_| self.release(base))?;
        self.place(&mut image, base, |image| {
            library::lead_to_kernel(image, &self.machine)
        })?;
        let found = exports(&image, base)?;
        let brought = Brought {
            parts: parts(&image, base),
            stamp: stamp_of(&image),
            base,
            len: image.bytes().len() as u64,
            thunks: None,
        };
        self.start(
            &brought,
            name,
            &path_in_windows(path),
            0,
            LoadingKind::Library,
        )?;
        if let Some(locks) = library::locks(&image) {
            self.order(OrderKind::PlaceLocks, base + u64::from(locks))?;
        }
        let offered = library::offered(&found);
        library::lend(&self.machine, &offered)?;
        Ok(self.publish(name, offered))
    }

    fn find(&self, import: &Import) -> Result<Option<u64>, NtStatus> {
        if KERNEL_LIBRARIES.contains(&import.library.as_str()) {
            if let Some(found) = self.machine.export(&import.name) {
                return Ok(Some(found));
            }
            let library = self.library(library::FILE)?;
            return Ok(library.get(&import.name).copied());
        }
        let library = if import.is_optional() {
            let Some(library) = import.host() else {
                return Ok(None);
            };
            self.library(&library)?
        } else {
            self.library(&import.library)?
        };
        let found = library.get(&import.name).copied();
        if import.name == FILTER_REGISTRAR {
            return self.watch_registrar(found);
        }
        Ok(found)
    }

    fn watch_registrar(&self, registrar: Option<u64>) -> Result<Option<u64>, NtStatus> {
        let own = ["RkFilterRegistrar", "RkRegisterFilter"].map(|name| self.machine.export(name));
        let (Some(registrar), [Some(place), Some(own)]) = (registrar, own) else {
            return Ok(registrar);
        };
        self.machine
            .write(place, &registrar.to_le_bytes())
            .map_err(failed)?;
        Ok(Some(own))
    }

    fn lay_out(&self, bytes: &[u8]) -> Result<(FlatImage, u64), NtStatus> {
        let file = Image::parse(bytes).map_err(damaged)?;
        if file.headers().machine != Architecture::X64 {
            return Err(INVALID_IMAGE_FORMAT);
        }
        let image = file.flatten().map_err(damaged)?;
        let base = self.order(OrderKind::Reserve, image.bytes().len() as u64)?;
        Ok((image, base))
    }

    fn place(
        &self,
        image: &mut FlatImage,
        base: u64,
        finish: impl FnOnce(&mut FlatImage) -> Result<(), NtStatus>,
    ) -> Result<(), NtStatus> {
        let moved = image.relocate(base).map_err(damaged);
        let moved = moved
            .and_then(|()| set_cookie(image, base))
            .and_then(|()| finish(image));
        let written = moved.and_then(|()| {
            let written = self.machine.write(base, image.bytes());
            written.map_err(failed)
        });
        written.inspect_err(|_| self.release(base))
    }

    fn finish(
        &self,
        image: &mut FlatImage,
        base: u64,
        path: &Path,
        role: Role,
    ) -> Result<Brought, NtStatus> {
        let bound = self.bind(image, path, role);
        let thunks = bound.inspect_err(|_| self.release(base))?;
        self.place(image, base, |_| Ok(()))?;
        Ok(Brought {
            parts: parts(image, base),
            stamp: stamp_of(image),
            base,
            len: image.bytes().len() as u64,
            thunks,
        })
    }

    fn bind(
        &self,
        image: &mut FlatImage,
        path: &Path,
        role: Role,
    ) -> Result<Option<Thunks>, NtStatus> {
        let is_traced = role.is_traced();
        let mut thunks = Vec::new();
        let mut missing = Vec::new();
        for import in imports(image)? {
            match self.find(&import)? {
                Some(address) if is_traced && !is_variable(&import.name) => {
                    thunks.push((import, Some(address)));
                }
                Some(address) => image
                    .patch(import.place, &address.to_le_bytes())
                    .map_err(damaged)?,
                None if role == Role::Library || import.is_optional() => {
                    thunks.push((import, None));
                }
                None => missing.push(format!("{}!{}", import.library, import.name)),
            }
        }
        if !missing.is_empty() {
            tracing::warn!(
                "driver {} needs what is missing: {}",
                path.display(),
                missing.join(", ")
            );
            return Err(ENTRY_POINT_NOT_FOUND);
        }
        if thunks.is_empty() {
            return Ok(None);
        }
        self.make_thunks(image, &thunks).map(Some)
    }

    fn make_thunks(
        &self,
        image: &mut FlatImage,
        wanted: &[(Import, Option<u64>)],
    ) -> Result<Thunks, NtStatus> {
        const THUNK_LEN: usize = 64;
        const RECORD_AT: usize = 32;
        let of_kernel = |name: &str| {
            let found = self.machine.export(name);
            found.ok_or(ENTRY_POINT_NOT_FOUND)
        };
        let (enter, refuse) = (of_kernel("RkTraceCall")?, of_kernel("RkMissing")?);
        let names_at = wanted.len() * THUNK_LEN;
        let names_len: usize = wanted.iter().map(|(import, _)| import.name.len()).sum();
        let len = ((names_at + names_len) as u64).next_multiple_of(PAGE_LEN);
        let address = self.order(OrderKind::Reserve, len)?;
        let mut bytes = vec![0; names_at];
        for (index, (import, target)) in wanted.iter().enumerate() {
            let at = index * THUNK_LEN;
            let name_at = address + bytes.len() as u64;
            bytes.extend(import.name.as_bytes());
            let record = address + (at + RECORD_AT) as u64;
            let next = if target.is_some() { enter } else { refuse };
            let mut code = vec![0x49, 0xbb];
            code.extend(record.to_le_bytes());
            code.extend([0x49, 0xba]);
            code.extend(next.to_le_bytes());
            code.extend([0x41, 0xff, 0xe2]);
            bytes[at..at + code.len()].copy_from_slice(&code);
            let words = [target.unwrap_or(0), name_at, import.name.len() as u64];
            for (word, place) in words.iter().zip(0..) {
                let start = at + RECORD_AT + place * 8;
                bytes[start..start + 8].copy_from_slice(&word.to_le_bytes());
            }
            image
                .patch(import.place, &(address + at as u64).to_le_bytes())
                .map_err(damaged)?;
        }
        self.machine.write(address, &bytes).map_err(failed)?;
        Ok(Thunks { address, len })
    }

    fn start(
        &self,
        Brought {
            parts,
            stamp,
            base,
            len,
            thunks,
        }: &Brought,
        object: &str,
        path: &str,
        entry: u64,
        kind: LoadingKind,
    ) -> Result<u64, NtStatus> {
        let (base, len) = (*base, *len);
        let is_new = matches!(kind, LoadingKind::Driver | LoadingKind::Library);
        if is_new {
            current().add_module(&Module {
                base,
                len,
                stamp: *stamp,
                path: path.to_owned(),
            });
        }
        const ROOM: u64 = 4 * PAGE_LEN;
        let mut parts = parts.clone();
        parts.extend(thunks.map(|Thunks { address, len }| Part {
            address,
            len,
            writes: 0,
            executes: 1,
        }));
        let told_at = self.order(OrderKind::Reserve, ROOM)?;
        let mut told = Told(vec![0; size_of::<Loading>()]);
        let service = object.rsplit('\\').next().unwrap_or_default();
        let key = format!("\\REGISTRY\\MACHINE\\SYSTEM\\ControlSet001\\Services\\{service}");
        let name = told.place(told_at, &to_utf16_bytes(object));
        let key = told.place(told_at, &to_utf16_bytes(&key));
        let path = told.place(told_at, &to_utf16_bytes(path));
        let bytes: Vec<u8> = parts.iter().flat_map(Flat::as_bytes).copied().collect();
        let [parts_at, _] = told.place(told_at, &bytes);
        let loading = Loading {
            base,
            len,
            entry,
            kind: kind as u64,
            name,
            key,
            path,
            parts: [parts_at, parts.len() as u64],
        };
        told.0[..size_of::<Loading>()].copy_from_slice(loading.as_bytes());
        let started = self
            .machine
            .write(told_at, &told.0)
            .map_err(failed)
            .and_then(|()| self.order(OrderKind::Load, told_at));
        self.release(told_at);
        if started.is_err() && is_new {
            current().forget_module(base);
            self.release(base);
            if let Some(thunks) = thunks {
                self.release(thunks.address);
            }
        }
        started
    }

    pub(super) fn driver(&self, service: &Service) -> Result<u64, NtStatus> {
        let name = service.name.to_ascii_lowercase();
        let known = self
            .known()
            .drivers
            .get(&name)
            .and_then(Option::as_ref)
            .map(|loaded| loaded.object);
        known.map_or_else(|| self.load(service), Ok)
    }

    pub(super) fn load(&self, service: &Service) -> Result<u64, NtStatus> {
        let name = service.name.to_ascii_lowercase();
        {
            let mut known = self.known();
            if known.drivers.contains_key(&name) {
                return Err(ALREADY_LOADED);
            }
            known.drivers.insert(name.clone(), None);
        }
        let loaded = self.load_driver(service);
        let mut known = self.known();
        match loaded {
            Ok(loaded) => {
                let object = loaded.object;
                known.drivers.insert(name, Some(loaded));
                Ok(object)
            }
            Err(status) => {
                known.drivers.remove(&name);
                Err(status)
            }
        }
    }

    fn load_driver(&self, service: &Service) -> Result<Loaded, NtStatus> {
        let (brought, entry) = {
            let _only = self
                .one_at_a_time
                .lock()
                .unwrap_or_else(PoisonError::into_inner);
            self.library(library::FILE)?;
            let file = read(&service.image)?;
            if service.is_added {
                signatures::check_driver(&service.image, &file)?;
            }
            let (mut image, base) = self.lay_out(&file)?;
            let brought = self.finish(&mut image, base, &service.image, Role::Driver)?;
            self.prepare_libraries()?;
            (brought, image.headers().entry_point)
        };
        let base = brought.base;
        tracing::debug!(
            service.name,
            base = format_args!("{base:#x}"),
            "driver loaded"
        );
        let entry = match entry {
            0 => 0,
            entry => base + u64::from(entry),
        };
        let object = self.start(
            &brought,
            &service.object_path(),
            &path_in_windows(&service.image),
            entry,
            LoadingKind::Driver,
        )?;
        Ok(Loaded {
            object,
            base,
            thunks: brought.thunks,
        })
    }

    pub(super) fn unload(&self, name: &str) -> Result<(), NtStatus> {
        let name = name.to_ascii_lowercase();
        let found = self.known().drivers.get_mut(&name).and_then(Option::take);
        let loaded = found.ok_or(NtStatus::OBJECT_NAME_NOT_FOUND)?;
        let unloaded = self.order(OrderKind::Unload, loaded.object);
        if let Err(status) = unloaded {
            self.known().drivers.insert(name, Some(loaded));
            return Err(status);
        }
        self.known().drivers.remove(&name);
        current().forget_module(loaded.base);
        self.release(loaded.base);
        if let Some(thunks) = loaded.thunks {
            self.release(thunks.address);
        }
        Ok(())
    }
}
