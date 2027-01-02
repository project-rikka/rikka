mod configuration;
mod packed;
mod providers;

use crate::bytes::array;
use std::sync::Arc;

use rikka_nt_abi::NtStatus;

use super::{Control, Device};
use crate::io::{Progress, Request};
use crate::text::from_utf16_bytes;

const RANDOM: u32 = 0x39_0008;
const RANDOM_AGAIN: u32 = 0x39_0004;
const CONFIGURATION: u32 = 0x39_0400;
const REQUEST_MARK: u32 = 0x1a2b_3c4d;
const RESOLVE_PROVIDERS: u32 = 0x2_0000;
const PROVIDER_REGISTRATION: u32 = 2;
const PROVIDER_NAMES: u32 = 3;
const REGISTER_FOR_CHANGES: u32 = 0x1_0500;
const UNREGISTER_FOR_CHANGES: u32 = 0x1_0501;
const HEADER_LEN: usize = 0x28;

#[derive(Debug)]
pub(crate) struct Cryptography;

impl Device for Cryptography {
    fn control(&self, call: Control, _request: &Arc<Request>) -> Result<Progress, NtStatus> {
        match call.code {
            RANDOM | RANDOM_AGAIN => {
                let mut bytes = vec![0; call.capacity];
                fill_random(&mut bytes)?;
                Ok(Progress::done(bytes))
            }
            CONFIGURATION => configure(&call.input, call.capacity),
            code => {
                tracing::debug!(
                    code = format_args!("{code:#x}"),
                    "unknown cryptography call"
                );
                Err(NtStatus::INVALID_DEVICE_REQUEST)
            }
        }
    }
}

/// Fills `bytes` from Linux's random source.
pub fn fill_random(bytes: &mut [u8]) -> Result<(), NtStatus> {
    let mut filled = 0;
    while filled < bytes.len() {
        let rest = &mut bytes[filled..];
        let count = unsafe { libc::getrandom(rest.as_mut_ptr().cast(), rest.len(), 0) };
        filled += usize::try_from(count).map_err(|_| NtStatus::UNSUCCESSFUL)?;
    }
    Ok(())
}

fn half(bytes: &[u8], at: usize) -> Option<u32> {
    array(bytes, at).map(u32::from_le_bytes)
}

fn text(request: &[u8], field: usize) -> Result<Option<String>, NtStatus> {
    let bytes = request
        .get(field..field + 8)
        .and_then(|bytes| bytes.try_into().ok())
        .ok_or(NtStatus::INVALID_PARAMETER)?;
    let at = u64::from_le_bytes(bytes);
    if at == packed::NONE {
        return Ok(None);
    }
    let rest = request
        .get(at as usize..)
        .ok_or(NtStatus::INVALID_PARAMETER)?;
    let len = rest
        .as_chunks::<2>()
        .0
        .iter()
        .position(|unit| *unit == [0, 0])
        .ok_or(NtStatus::INVALID_PARAMETER)?;
    from_utf16_bytes(&rest[..len * 2]).map(Some)
}

fn configure(request: &[u8], capacity: usize) -> Result<Progress, NtStatus> {
    const INTERFACE_AT: usize = 0x10;
    const FUNCTION_AT: usize = 0x18;
    const PROVIDER_AT: usize = 0x20;
    if request.len() < HEADER_LEN || half(request, 0) != Some(REQUEST_MARK) {
        return Err(NtStatus::INVALID_PARAMETER);
    }
    let function = half(request, 4).unwrap_or_default();
    if matches!(function, REGISTER_FOR_CHANGES | UNREGISTER_FOR_CHANGES) {
        return Ok(Progress::done(Vec::new()));
    }
    match function {
        RESOLVE_PROVIDERS => {}
        PROVIDER_REGISTRATION => return Ok(reply(providers::registration(request)?, capacity)),
        PROVIDER_NAMES => return Ok(reply(providers::list(), capacity)),
        function => return Ok(reply(configuration::answer(function, request)?, capacity)),
    }
    let interface = half(request, INTERFACE_AT).unwrap_or_default();
    let algorithm = text(request, FUNCTION_AT)?;
    let provider = text(request, PROVIDER_AT)?;
    let found = providers::resolve(interface, algorithm.as_deref(), provider.as_deref());
    tracing::trace!(
        interface,
        algorithm,
        provider,
        count = found.len(),
        "algorithm wanted"
    );
    if found.is_empty() {
        tracing::debug!(interface, algorithm, provider, "no such algorithm");
        return Err(NtStatus::NOT_FOUND);
    }
    Ok(reply(providers::references(&found), capacity))
}

fn reply(bytes: Vec<u8>, capacity: usize) -> Progress {
    if bytes.len() > capacity {
        let mut answer = NtStatus::BUFFER_TOO_SMALL.0.to_le_bytes().to_vec();
        answer.extend((bytes.len() as u32).to_le_bytes());
        return Progress::Done {
            status: NtStatus::BUFFER_OVERFLOW,
            bytes: answer,
        };
    }
    Progress::done(bytes)
}

fn strings(data: &[u8]) -> Vec<String> {
    from_utf16_bytes(data)
        .unwrap_or_default()
        .split('\0')
        .filter(|text| !text.is_empty())
        .map(str::to_owned)
        .collect()
}
