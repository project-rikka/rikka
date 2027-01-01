use std::io;

use rikka_nt_abi::NtStatus;

pub(crate) const SUCCESS: u32 = 0;
pub(crate) const FILE_NOT_FOUND: u32 = 2;
pub(crate) const ACCESS_DENIED: u32 = 5;
pub(crate) const INVALID_HANDLE: u32 = 6;
pub(crate) const SHARING_VIOLATION: u32 = 32;
pub(crate) const HANDLE_EOF: u32 = 38;
pub(crate) const NOT_SUPPORTED: u32 = 50;
pub(crate) const INVALID_PARAMETER: u32 = 87;
pub(crate) const INSUFFICIENT_BUFFER: u32 = 122;
pub(crate) const ALREADY_EXISTS: u32 = 183;
pub(crate) const MORE_DATA: u32 = 234;
pub(crate) const OPERATION_ABORTED: u32 = 995;
pub(crate) const IO_PENDING: u32 = 997;
pub(crate) const NO_ACCESS: u32 = 998;
pub(crate) const CONNECTION_INVALID: u32 = 1229;
pub(crate) const REVISION_MISMATCH: u32 = 1306;
pub(crate) const NO_SYSTEM_RESOURCES: u32 = 1450;

pub(crate) fn of_status(status: NtStatus) -> u32 {
    match status {
        NtStatus::SUCCESS => SUCCESS,
        NtStatus::PENDING => IO_PENDING,
        NtStatus::BUFFER_OVERFLOW => MORE_DATA,
        NtStatus::END_OF_FILE => HANDLE_EOF,
        NtStatus::CANCELLED => OPERATION_ABORTED,
        NtStatus::CONNECTION_INVALID => CONNECTION_INVALID,
        NtStatus::ACCESS_VIOLATION => NO_ACCESS,
        NtStatus::INVALID_PARAMETER => INVALID_PARAMETER,
        NtStatus::INSUFFICIENT_RESOURCES => NO_SYSTEM_RESOURCES,
        _ => INVALID_HANDLE,
    }
}

pub(crate) fn of_listening(error: &io::Error) -> u32 {
    match error.kind() {
        io::ErrorKind::AddrInUse => SHARING_VIOLATION,
        io::ErrorKind::PermissionDenied => ACCESS_DENIED,
        io::ErrorKind::AddrNotAvailable => INVALID_PARAMETER,
        _ => NO_SYSTEM_RESOURCES,
    }
}
