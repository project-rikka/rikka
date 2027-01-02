use std::fs;
use std::io::Read;
use std::os::fd::OwnedFd;
use std::path::Path;
use std::sync::Arc;

use rikka_nt_abi::{Handle, NtStatus};
use rikka_nt_protection::{Protection, Strength};

use crate::Error;
use crate::cpu::User;
use crate::files::File;
use crate::images::LoadedImage;
use crate::objects::{Object, Section, SectionContents};
use crate::process::{Born, Process};
use crate::registry::OpenKey;
use crate::session::Session;

const EXECUTION_OPTIONS: &str = "\\REGISTRY\\MACHINE\\SOFTWARE\\Microsoft\\Windows NT\\\
     CurrentVersion\\Image File Execution Options";
const SECTION_ALL_ACCESS: u32 = 0x000f_001f;
const FILE_GENERIC_READ: u32 = 0x0012_0089;
const KEY_READ: u32 = 0x0002_0019;
const IMAGE_FILE_DLL: u16 = 0x2000;

pub(super) enum Refusal {
    Unknown(NtStatus),
    NoFile(NtStatus),
    NoImage(NtStatus, Handle),
    IsLibrary { characteristics: u16 },
    HasDebugger { options: Handle },
}

impl From<NtStatus> for Refusal {
    fn from(status: NtStatus) -> Self {
        Self::Unknown(status)
    }
}

#[derive(Clone, Copy)]
pub(super) struct Report(pub(super) User<u8>);

impl Report {
    const STATE: usize = 8;
    const DETAILS: usize = 0x10;
    const SKIPS_DEBUGGER: u32 = 1 << 2;

    const NO_FILE: u32 = 1;
    const NO_IMAGE: u32 = 2;
    const IS_LIBRARY: u32 = 3;
    const HAS_DEBUGGER: u32 = 5;
    const SUCCESS: u32 = 6;

    fn write(self, state: u32, details: &[u64]) -> Result<(), NtStatus> {
        let Some(to) = self.0.given() else {
            return Ok(());
        };
        to.byte_offset(Self::STATE).cast::<u32>().write(state)?;
        to.byte_offset(Self::DETAILS)
            .cast::<u64>()
            .write_all(details)
    }

    fn skips_debugger(self) -> Result<bool, NtStatus> {
        let Some(from) = self.0.given() else {
            return Ok(true);
        };
        let flags = from.byte_offset(Self::DETAILS).cast::<u32>().read()?;
        Ok(flags & Self::SKIPS_DEBUGGER != 0)
    }

    pub(super) fn refuse(self, refusal: Refusal) -> NtStatus {
        let (status, state, detail) = match refusal {
            Refusal::Unknown(status) => return status,
            Refusal::NoFile(status) => (status, Self::NO_FILE, 0),
            Refusal::NoImage(status, file) => (status, Self::NO_IMAGE, file.0),
            Refusal::IsLibrary { characteristics } => (
                NtStatus::INVALID_IMAGE_FORMAT,
                Self::IS_LIBRARY,
                characteristics.into(),
            ),
            Refusal::HasDebugger { options } => {
                (NtStatus::OBJECT_PATH_INVALID, Self::HAS_DEBUGGER, options.0)
            }
        };
        self.write(state, &[detail]).err().unwrap_or(status)
    }

    pub(super) fn succeed(self, born: &Born, program: &LoadedImage) -> Result<(), NtStatus> {
        if self.0.is_null() {
            return Ok(());
        }
        let section = Section::new(SectionContents::Image(born.process.program.clone()));
        let section = Process::current().handles.insert(
            Arc::new(Object::Section(section)),
            SECTION_ALL_ACCESS,
            false,
        );
        let file = hand_out_image(program.path())?;
        self.write(
            Self::SUCCESS,
            &[
                created_as(born.process.protection),
                file.0,
                section.0,
                born.parameters,
                0,
                born.process.peb,
                0,
                0,
                0,
            ],
        )
    }
}

fn created_as(protection: Option<Protection>) -> u64 {
    const PROTECTED: u64 = 1 << 0;
    const PROTECTED_LIGHT: u64 = 1 << 4;
    match protection.map(|protection| protection.strength) {
        Some(Strength::Full) => PROTECTED,
        Some(Strength::Light) => PROTECTED | PROTECTED_LIGHT,
        None => 0,
    }
}

pub(super) fn program_at(path: &Path, report: Report) -> Result<Arc<LoadedImage>, Refusal> {
    let session = Session::current();
    if !session.volume.layers().actual(path).is_file() {
        return Err(Refusal::NoFile(NtStatus::OBJECT_NAME_NOT_FOUND));
    }
    if !report.skips_debugger()?
        && let Some(options) = options_with_debugger(path)
    {
        return Err(Refusal::HasDebugger { options });
    }
    let program = match session.images.open(path) {
        Ok(program) => program,
        Err(error) => {
            tracing::debug!("not a program: {error}");
            return Err(Refusal::NoImage(
                status_of(&error, path),
                hand_out_image(path)?,
            ));
        }
    };
    let headers = program.headers();
    if headers.characteristics & IMAGE_FILE_DLL != 0 {
        return Err(Refusal::IsLibrary {
            characteristics: headers.dll_characteristics,
        });
    }
    Ok(program)
}

fn options_with_debugger(program: &Path) -> Option<Handle> {
    let name = program.file_name()?.to_str()?;
    let key = Session::current()
        .registry
        .open(None, &format!("{EXECUTION_OPTIONS}\\{name}"))
        .ok()?;
    key.value("Debugger")?;
    let object = Arc::new(Object::Key(OpenKey::new(key, None)));
    Some(Process::current().handles.insert(object, KEY_READ, false))
}

pub(super) fn status_of(error: &Error, path: &Path) -> NtStatus {
    const SIGNATURE: &[u8; 2] = b"MZ";
    if !matches!(error, Error::Image { .. }) {
        tracing::warn!("failed to load image: {error}");
        return NtStatus::INVALID_FILE_FOR_SECTION;
    }
    let place = Session::current().volume.layers().actual(path);
    let mut start = [0; SIGNATURE.len()];
    let read = fs::File::open(place).and_then(|mut file| file.read_exact(&mut start));
    if read.is_ok() && start != *SIGNATURE {
        NtStatus::INVALID_IMAGE_NOT_MZ
    } else {
        NtStatus::INVALID_IMAGE_FORMAT
    }
}

pub(super) fn hand_out_image(path: &Path) -> Result<Handle, NtStatus> {
    let place = Session::current().volume.layers().actual(path);
    let file = fs::File::open(place).map_err(|_| NtStatus::OBJECT_NAME_NOT_FOUND)?;
    let file = File::new(OwnedFd::from(file), path.to_owned(), FILE_GENERIC_READ, 0);
    let handles = &Process::current().handles;
    Ok(handles.insert(Arc::new(Object::File(file)), FILE_GENERIC_READ, false))
}
