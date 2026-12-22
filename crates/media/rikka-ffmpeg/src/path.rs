use std::ffi::CString;
use std::path::Path;

use crate::error::{Error, Result};

const SCHEME: &[u8] = b"file:";

#[cfg(unix)]
fn path_bytes(path: &Path) -> Result<&[u8]> {
    use std::os::unix::ffi::OsStrExt;
    Ok(path.as_os_str().as_bytes())
}

#[cfg(windows)]
fn path_bytes(path: &Path) -> Result<&[u8]> {
    path.to_str()
        .map(str::as_bytes)
        .ok_or_else(|| Error::Unsupported("path is not valid Unicode".into()))
}

pub(crate) fn file_url(path: &Path) -> Result<CString> {
    CString::new([SCHEME, path_bytes(path)?].concat())
        .map_err(|_| Error::Unsupported("path contains NUL".into()))
}
