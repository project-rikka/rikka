use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};

use rikka_nt_abi::NtStatus;

use super::{Control, Device};
use crate::io::{Progress, Request};

const ENGINE: [&str; 4] = ["ipsecdospdevice", "nxtipsecdevice", "wfpale", "wfpdev"];
const FIREWALL: &str = "mpsdevice";

pub(super) fn open(name: &str) -> Option<Arc<dyn Device>> {
    match name {
        name if ENGINE.contains(&name) => Some(Arc::new(Engine)),
        FIREWALL => Some(Arc::new(Firewall)),
        _ => None,
    }
}

#[derive(Debug)]
struct Engine;

impl Device for Engine {
    fn control(&self, call: Control, _request: &Arc<Request>) -> Result<Progress, NtStatus> {
        const HOLD_TOKEN: u32 = 0x12_8000;
        const ADD_INDEX: u32 = 0x12_8004;
        const ADD_CALLOUT: u32 = 0x12_801c;
        const FIRST_NUMBER: u64 = 0x1000;
        static NEXT_NUMBER: AtomicU64 = AtomicU64::new(FIRST_NUMBER);
        tracing::trace!(
            code = format_args!("{:#x}", call.code),
            len = call.input_len,
            capacity = call.capacity,
            "call of network filters"
        );
        let mut answer = match call.code {
            HOLD_TOKEN | ADD_INDEX | ADD_CALLOUT => NEXT_NUMBER
                .fetch_add(1, Ordering::Relaxed)
                .to_le_bytes()
                .to_vec(),
            _ => Vec::new(),
        };
        answer.resize(call.capacity, 0);
        Ok(Progress::done(answer))
    }
}

#[derive(Debug)]
struct Firewall;

impl Device for Firewall {
    fn control(&self, call: Control, request: &Arc<Request>) -> Result<Progress, NtStatus> {
        const NEXT_NOTICE: u32 = 0x7d00_8004;
        match call.code {
            NEXT_NOTICE => {
                request.defer();
                Ok(Progress::Pending)
            }
            code => {
                let code = format_args!("{code:#x}");
                tracing::debug!(code, "unknown call of firewall");
                Err(NtStatus::INVALID_DEVICE_REQUEST)
            }
        }
    }
}
