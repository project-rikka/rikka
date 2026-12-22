use std::fs::{File, OpenOptions};
use std::io;
use std::os::windows::fs::OpenOptionsExt as _;
use std::os::windows::io::AsRawHandle as _;
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};

use windows::Win32::Storage::FileSystem::FILE_SHARE_READ;

const FOLDER: &str = "logs";
const EXTENSION: &str = "log";

static BESIDE_PROGRAM: AtomicBool = AtomicBool::new(false);

pub(crate) struct LogFile {
    pub(crate) file: File,
    pub(crate) refused_beside_program: Option<io::Error>,
}

pub(crate) fn keep_beside_program() {
    BESIDE_PROGRAM.store(true, Ordering::Relaxed);
}

pub(crate) fn log_file() -> Option<LogFile> {
    if !io::stderr().as_raw_handle().is_null() {
        return None;
    }
    let program = std::env::current_exe().ok()?;
    let mut refused_beside_program = None;
    if BESIDE_PROGRAM.load(Ordering::Relaxed) {
        match open(&program.with_extension(EXTENSION)) {
            Ok(file) => {
                return Some(LogFile {
                    file,
                    refused_beside_program,
                });
            }
            Err(error) => refused_beside_program = Some(error),
        }
    }
    let folder = rikka_dirs::Paths::resolve().ok()?.state_dir().join(FOLDER);
    rikka_dirs::ensure(&folder).ok()?;
    let name = program.file_stem()?;
    let file = open(&folder.join(name).with_extension(EXTENSION)).ok()?;
    Some(LogFile {
        file,
        refused_beside_program,
    })
}

fn open(path: &Path) -> io::Result<File> {
    let unwritten = OpenOptions::new()
        .write(true)
        .create(true)
        .truncate(false)
        .share_mode(FILE_SHARE_READ.0)
        .open(path);
    if let Ok(unwritten) = unwritten {
        unwritten.set_len(0)?;
    }
    OpenOptions::new().append(true).create(true).open(path)
}
