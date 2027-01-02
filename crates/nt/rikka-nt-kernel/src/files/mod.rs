mod attributes;
mod caching;
pub(crate) mod entries;
mod file;
pub(crate) mod journal;
mod listing;
mod locate;
pub(crate) mod marks;
mod numbers;
mod opening;
mod pipe;
pub(crate) mod reparse;
mod sharing;
pub(crate) mod streams;

pub(crate) use attributes::{Attributes, flag, mark, mark_sparse};
pub(crate) use caching::Wish as CacheWish;
pub(crate) use entries::replace_contents;
pub(crate) use file::{Disk, File, FileKind};
pub(crate) use listing::Listing;
pub(crate) use locate::{Location, locate};
pub(crate) use marks::{SECURITY, get as attribute, set as set_attribute};
pub(crate) use numbers::KnownNumbers;
pub(crate) use opening::{
    CREATE, CREATED, DIRECTORY_FILE, OPEN, OPENED, OVERWRITE_IF, Wish, missing, open, right,
};
pub(crate) use sharing::OpenFiles;

use rikka_nt_abi::NtStatus;
use rustix::io::Errno;

pub(crate) fn refused(error: Errno) -> NtStatus {
    match error {
        Errno::NOENT => NtStatus::OBJECT_NAME_NOT_FOUND,
        Errno::NOTDIR => NtStatus::OBJECT_PATH_NOT_FOUND,
        Errno::EXIST => NtStatus::OBJECT_NAME_COLLISION,
        Errno::ACCESS | Errno::PERM | Errno::ROFS => NtStatus::ACCESS_DENIED,
        Errno::ISDIR => NtStatus::FILE_IS_A_DIRECTORY,
        Errno::NOTEMPTY => NtStatus::DIRECTORY_NOT_EMPTY,
        Errno::NOSPC | Errno::DQUOT => NtStatus::DISK_FULL,
        Errno::FAULT => NtStatus::ACCESS_VIOLATION,
        Errno::INVAL => NtStatus::INVALID_PARAMETER,
        Errno::NAMETOOLONG => NtStatus::OBJECT_NAME_INVALID,
        Errno::PIPE => NtStatus(0xc000_014b),
        Errno::XDEV => NtStatus(0xc000_00d4),
        Errno::MLINK => NtStatus(0xc000_0265),
        Errno::LOOP => NtStatus(0xc000_0280),
        Errno::FBIG => NtStatus::DISK_FULL,
        Errno::OPNOTSUPP => NtStatus::INVALID_DEVICE_REQUEST,
        Errno::BUSY | Errno::TXTBSY => NtStatus::SHARING_VIOLATION,
        _ => NtStatus::UNSUCCESSFUL,
    }
}
