use std::os::fd::{AsRawFd, OwnedFd};
use std::os::unix::ffi::OsStrExt;

use rikka_nt_abi::NtStatus;
use rikka_nt_abi::layout::{narrow_parameters, narrow_peb, parameters, peb};
use rustix::fs::{Mode, OFlags};

use super::address::Address;
use crate::cpu::User;
use crate::process::Process;
use crate::subsystem::host_path;
use crate::text::from_utf16_bytes_lossy;

/// A socket address as Linux takes it, holding the folder its name goes
/// through open.
pub(super) struct Host {
    pub(super) address: Address,
    _folder: Option<OwnedFd>,
}

pub(super) fn host(address: &Address) -> Result<Host, NtStatus> {
    let plain = |address| {
        Ok(Host {
            address,
            _folder: None,
        })
    };
    let Some(path) = address.unix_path() else {
        return plain(*address);
    };
    if path.is_empty() {
        return plain(Address::autobound());
    }
    let name = std::str::from_utf8(path).map_err(|_| NtStatus::INVALID_PARAMETER)?;
    let path = host_path(&full_name(name)?);
    let (Some(folder), Some(file)) = (path.parent(), path.file_name()) else {
        return Err(NtStatus::INVALID_PARAMETER);
    };
    let flags = OFlags::PATH | OFlags::DIRECTORY | OFlags::CLOEXEC;
    let folder = rustix::fs::open(folder, flags, Mode::empty())
        .map_err(|_| NtStatus::OBJECT_PATH_NOT_FOUND)?;
    let mut through = format!("/proc/self/fd/{}/", folder.as_raw_fd()).into_bytes();
    through.extend_from_slice(file.as_bytes());
    Ok(Host {
        address: Address::unix(&through)?,
        _folder: Some(folder),
    })
}

fn full_name(name: &str) -> Result<String, NtStatus> {
    let name = name.replace('/', "\\");
    let name = name.strip_prefix("\\\\?\\").unwrap_or(&name);
    if name.get(1..3) == Some(":\\") {
        return Ok(name.to_owned());
    }
    let folder = current_directory()?;
    let base = if name.starts_with('\\') {
        folder.get(..2).ok_or(NtStatus::OBJECT_PATH_NOT_FOUND)?
    } else {
        &folder
    };
    Ok(format!("{base}{name}"))
}

fn current_directory() -> Result<String, NtStatus> {
    let process = Process::current();
    let (len, buffer) = match &process.narrow {
        Some(narrow) => {
            let block =
                User::<u32>::new(narrow.peb + narrow_peb::PROCESS_PARAMETERS as u64).read()?;
            let at = u64::from(block) + narrow_parameters::CURRENT_DIRECTORY as u64;
            let [len, buffer] = User::<[u32; 2]>::new(at).read()?;
            (len as u16, buffer.into())
        }
        None => {
            let block = User::<u64>::new(process.peb + peb::PROCESS_PARAMETERS as u64).read()?;
            let at = block + parameters::CURRENT_DIRECTORY as u64;
            let [len, buffer] = User::<[u64; 2]>::new(at).read()?;
            (len as u16, buffer)
        }
    };
    let text = User::<u8>::new(buffer).read_all(len.into())?;
    Ok(from_utf16_bytes_lossy(&text))
}
