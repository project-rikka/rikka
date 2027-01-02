use std::os::fd::OwnedFd;
use std::path::Path;

use rikka_nt_abi::NtStatus;
use rikka_nt_journal::reason as change;
use rustix::fs::{Mode, OFlags};
use rustix::io::Errno;

use super::attributes::{self, Attributes, flag};
use super::entries;
use super::file::{Disk, File};
use super::refused;
use super::reparse::Link;
use super::streams::{self, Named, Stream};
use crate::session::Session;

const SUPERSEDE: u32 = 0;
pub(crate) const OPEN: u32 = 1;
pub(crate) const CREATE: u32 = 2;
const OPEN_IF: u32 = 3;
const OVERWRITE: u32 = 4;
pub(crate) const OVERWRITE_IF: u32 = 5;

const OVERWRITTEN_WHOLE: u64 = 0;
pub(crate) const OPENED: u64 = 1;
pub(crate) const CREATED: u64 = 2;
const OVERWRITTEN: u64 = 3;

pub(crate) const DIRECTORY_FILE: u32 = 0x0000_0001;
const NON_DIRECTORY_FILE: u32 = 0x0000_0040;
const DELETE_ON_CLOSE: u32 = 0x0000_1000;
const OPEN_REPARSE_POINT: u32 = 0x0020_0000;

pub(crate) mod right {
    pub(crate) const READ_DATA: u32 = 0x0001;
    pub(crate) const WRITE_DATA: u32 = 0x0002;
    pub(crate) const APPEND_DATA: u32 = 0x0004;
    pub(crate) const EXECUTE: u32 = 0x0020;
    pub(crate) const WRITE_ATTRIBUTES: u32 = 0x0100 | 0x0010;
    pub(crate) const CHANGE_SECURITY: u32 = 0x0004_0000 | 0x0008_0000;
    pub(crate) const MAXIMUM_ALLOWED: u32 = 0x0200_0000;
    pub(crate) const GENERIC_ALL: u32 = 0x1000_0000;
    pub(crate) const GENERIC_EXECUTE: u32 = 0x2000_0000;
    pub(crate) const GENERIC_WRITE: u32 = 0x4000_0000;
    pub(crate) const GENERIC_READ: u32 = 0x8000_0000;
}

const READS: u32 = right::READ_DATA
    | right::EXECUTE
    | right::GENERIC_READ
    | right::GENERIC_EXECUTE
    | right::GENERIC_ALL;
const WRITES: u32 =
    right::WRITE_DATA | right::APPEND_DATA | right::GENERIC_WRITE | right::GENERIC_ALL;

const CHANGES: u32 =
    WRITES | right::WRITE_ATTRIBUTES | right::CHANGE_SECURITY | right::MAXIMUM_ALLOWED;

const TAG_NOT_HANDLED: NtStatus = NtStatus(0xc000_0279);

#[derive(Clone, Copy, Debug)]
pub(crate) struct Wish {
    pub(crate) access: u32,
    pub(crate) disposition: u32,
    pub(crate) options: u32,
    pub(crate) sharing: u32,
    pub(crate) flags: u32,
    pub(crate) wants_directory: bool,
}

impl Wish {
    fn has(&self, option: u32) -> bool {
        self.options & option != 0
    }

    fn wants(&self, rights: u32) -> bool {
        self.access & rights != 0
    }

    fn reads(&self) -> bool {
        self.wants(READS)
    }

    fn writes(&self) -> bool {
        self.wants(WRITES)
    }

    fn changes(&self) -> bool {
        self.overwrites() || self.wants(CHANGES)
    }

    fn overwrites(&self) -> bool {
        matches!(self.disposition, SUPERSEDE | OVERWRITE | OVERWRITE_IF)
    }

    fn may_create(&self) -> bool {
        !matches!(self.disposition, OPEN | OVERWRITE)
    }

    fn flags(&self) -> OFlags {
        let writes = self.writes() || self.overwrites();
        let mode = match (self.reads(), writes) {
            _ if self.wants(right::MAXIMUM_ALLOWED) => OFlags::RDWR,
            (true, true) => OFlags::RDWR,
            (false, true) if !self.overwrites() => OFlags::WRONLY,
            (false, true) => OFlags::RDWR,
            _ => OFlags::RDONLY,
        };
        mode | OFlags::CLOEXEC | OFlags::NOCTTY
    }

    fn check_kind(&self, is_directory: bool) -> Result<(), NtStatus> {
        if is_directory && self.has(NON_DIRECTORY_FILE) {
            return Err(NtStatus::FILE_IS_A_DIRECTORY);
        }
        if !is_directory && (self.has(DIRECTORY_FILE) || self.wants_directory) {
            return Err(NtStatus::NOT_A_DIRECTORY);
        }
        Ok(())
    }
}

pub(crate) fn missing(path: &Path) -> NtStatus {
    let layers = Session::current().volume.layers();
    if path
        .parent()
        .is_some_and(|folder| layers.is_directory(folder))
    {
        NtStatus::OBJECT_NAME_NOT_FOUND
    } else {
        NtStatus::OBJECT_PATH_NOT_FOUND
    }
}

fn check_unchanged(path: &Path, wish: &Wish) -> Result<(), NtStatus> {
    let known = Attributes::of_path(path)?;
    let identity = (known.volume, known.index);
    let open_files = &Session::current().open_files;
    open_files
        .open(identity, wish.access, wish.sharing)
        .map(drop)
}

fn open_existing(path: &Path, wish: &Wish) -> Result<Option<OwnedFd>, NtStatus> {
    let layers = Session::current().volume.layers();
    if wish.changes() && layers.is_unchanged(path) {
        check_unchanged(path, wish)?;
        layers.bring_up(path).map_err(refused)?;
    }
    let place = layers.actual(path);
    let open = |flags: OFlags| rustix::fs::open(&*place, flags, Mode::empty());
    let flags = wish.flags();
    let plain = OFlags::RDONLY | OFlags::CLOEXEC | OFlags::NOCTTY;
    let touches_data = wish.reads() || wish.writes() || wish.overwrites();
    let opened = match open(flags) {
        Err(Errno::ISDIR) => open(plain | OFlags::DIRECTORY),
        Err(Errno::ACCESS | Errno::PERM | Errno::ROFS | Errno::TXTBSY)
            if wish.wants(right::MAXIMUM_ALLOWED) =>
        {
            open(plain)
        }
        opened => opened,
    };
    let opened = match opened {
        Err(Errno::ACCESS | Errno::PERM | Errno::NXIO) if !touches_data => {
            open(OFlags::PATH | OFlags::CLOEXEC)
        }
        opened => opened,
    };
    match opened {
        Ok(file) => Ok(Some(file)),
        Err(Errno::NOENT) if wish.may_create() => Ok(None),
        Err(Errno::NOENT) => Err(missing(path)),
        Err(error) => Err(refused(error)),
    }
}

fn use_existing(file: OwnedFd, path: &Path, wish: &Wish) -> Result<(File, u64), NtStatus> {
    const CANNOT_DELETE: NtStatus = NtStatus::CANNOT_DELETE;
    let known = Attributes::of_file(&file, path)?;
    wish.check_kind(known.is_directory())?;
    if known.flags & flag::REPARSE_POINT != 0 && !wish.has(OPEN_REPARSE_POINT) {
        return Err(TAG_NOT_HANDLED);
    }
    if wish.has(DELETE_ON_CLOSE) && known.is_read_only() && !known.is_directory() {
        return Err(CANNOT_DELETE);
    }
    if wish.overwrites() {
        if known.is_directory() {
            return Err(NtStatus::FILE_IS_A_DIRECTORY);
        }
        let kept = known.flags & (flag::HIDDEN | flag::SYSTEM);
        if kept & !wish.flags != 0 && path.starts_with(Session::current().volume.root()) {
            return Err(NtStatus::ACCESS_DENIED);
        }
    }
    let identity = (known.volume, known.index);
    let open_files = &Session::current().open_files;
    let opened = open_files.open(identity, wish.access, wish.sharing)?;
    if wish.overwrites() {
        rustix::fs::ftruncate(&file, 0).map_err(refused)?;
        streams::forget(&file)?;
        let flags = wish.flags & flag::SETTABLE | flag::ARCHIVE;
        attributes::mark(&file, path, Some(flags), None)?;
    }
    let done = match wish.disposition {
        SUPERSEDE => OVERWRITTEN_WHOLE,
        OVERWRITE | OVERWRITE_IF => OVERWRITTEN,
        _ => OPENED,
    };
    let disk = Disk::new(file, path.to_owned(), Some(opened));
    if wish.overwrites() {
        disk.note_change(change::DATA_TRUNCATION);
    }
    Ok((File::on_disk(disk, wish.access, wish.options), done))
}

fn make(path: &Path, wish: &Wish) -> Result<Option<(File, u64)>, NtStatus> {
    let made = if wish.has(DIRECTORY_FILE) {
        entries::make_folder(path).and_then(|()| {
            let flags = OFlags::RDONLY | OFlags::DIRECTORY | OFlags::CLOEXEC;
            rustix::fs::open(path, flags, Mode::empty())
        })
    } else if wish.wants_directory {
        return Err(NtStatus::OBJECT_NAME_INVALID);
    } else {
        let flags = wish.flags() | OFlags::CREATE | OFlags::EXCL;
        entries::adding(path, || {
            rustix::fs::open(path, flags, attributes::mode_of(wish.flags))
        })
    };
    let file = match made {
        Ok(file) => file,
        Err(Errno::EXIST) if wish.disposition != CREATE => return Ok(None),
        Err(Errno::NOENT | Errno::NOTDIR) => return Err(NtStatus::OBJECT_PATH_NOT_FOUND),
        Err(error) => return Err(refused(error)),
    };
    attributes::mark_new(&file, path, wish.flags)?;
    let stat = rustix::fs::fstat(&file).map_err(refused)?;
    let identity = (stat.st_dev, stat.st_ino);
    let open_files = &Session::current().open_files;
    let opened = open_files.open(identity, wish.access, wish.sharing)?;
    let disk = Disk::new(file, path.to_owned(), Some(opened));
    disk.note_change(change::FILE_CREATE);
    let file = File::on_disk(disk, wish.access, wish.options);
    Ok(Some((file, CREATED)))
}

fn open_link(path: &Path, link: &Link, wish: &Wish) -> Result<(File, u64), NtStatus> {
    if wish.disposition == CREATE {
        return Err(NtStatus::OBJECT_NAME_COLLISION);
    }
    wish.check_kind(link.is_directory())?;
    let flags = OFlags::PATH | OFlags::NOFOLLOW | OFlags::CLOEXEC;
    let place = Session::current().volume.layers().actual(path);
    let file = rustix::fs::open(&*place, flags, Mode::empty()).map_err(refused)?;
    let disk = Disk::of_link(file, path.to_owned(), link.is_directory());
    Ok((File::on_disk(disk, wish.access, wish.options), OPENED))
}

fn open_stream(path: &Path, name: &str, wish: &Wish) -> Result<(File, u64), NtStatus> {
    if wish.has(DIRECTORY_FILE) || wish.wants_directory {
        return Err(NtStatus::NOT_A_DIRECTORY);
    }
    let was_made = if Session::current().volume.layers().exists(path) {
        false
    } else if wish.may_create() {
        let plain = Wish {
            access: 0,
            disposition: OPEN_IF,
            ..*wish
        };
        make(path, &plain)?;
        true
    } else {
        return Err(missing(path));
    };
    let writes = wish.writes() || wish.overwrites();
    let (stream, memory, was_there) = Stream::open(path, name, writes, wish.may_create())?;
    if was_there && wish.disposition == CREATE {
        return Err(NtStatus::OBJECT_NAME_COLLISION);
    }
    if wish.overwrites() {
        rustix::fs::ftruncate(&memory, 0).map_err(refused)?;
    }
    let done = match (was_made || !was_there, wish.overwrites()) {
        (true, _) => CREATED,
        (false, true) => OVERWRITTEN,
        (false, false) => OPENED,
    };
    let disk = Disk::of_stream(OwnedFd::from(memory), path.to_owned(), stream);
    Ok((File::on_disk(disk, wish.access, wish.options), done))
}

pub(crate) fn open(path: &Path, named: &Named, wish: &Wish) -> Result<(File, u64), NtStatus> {
    const TRIES: usize = 8;
    if let Named::Stream(name) = named {
        return open_stream(path, name, wish);
    }
    if wish.has(OPEN_REPARSE_POINT)
        && let Some(link) = Link::at(path)
    {
        return open_link(path, &link, wish);
    }
    for _ in 0..TRIES {
        if wish.disposition != CREATE
            && let Some(file) = open_existing(path, wish)?
        {
            return use_existing(file, path, wish);
        }
        if let Some(made) = make(path, wish)? {
            return Ok(made);
        }
    }
    Err(NtStatus::UNSUCCESSFUL)
}
