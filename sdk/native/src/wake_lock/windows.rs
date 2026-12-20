use windows::Win32::Foundation::{CloseHandle, HANDLE};
use windows::Win32::System::Power::{
    POWER_REQUEST_TYPE, PowerClearRequest, PowerCreateRequest, PowerRequestDisplayRequired,
    PowerRequestSystemRequired, PowerSetRequest,
};
use windows::Win32::System::Threading::{
    POWER_REQUEST_CONTEXT_SIMPLE_STRING, REASON_CONTEXT, REASON_CONTEXT_0,
};
use windows::core::PWSTR;

use super::Wake;

const POWER_REQUEST_CONTEXT_VERSION: u32 = 0;

#[derive(Debug)]
pub(super) struct Hold {
    request: HANDLE,
    kinds: Vec<POWER_REQUEST_TYPE>,
}

unsafe impl Send for Hold {}

impl Hold {
    pub(super) fn acquire(wake: Wake, _who: &str, reason: &str) -> windows::core::Result<Hold> {
        let mut text: Vec<u16> = reason.encode_utf16().chain(Some(0)).collect();
        let context = REASON_CONTEXT {
            Version: POWER_REQUEST_CONTEXT_VERSION,
            Flags: POWER_REQUEST_CONTEXT_SIMPLE_STRING,
            Reason: REASON_CONTEXT_0 {
                SimpleReasonString: PWSTR(text.as_mut_ptr()),
            },
        };
        let request = unsafe { PowerCreateRequest(&raw const context) }?;
        let kinds = match wake {
            Wake::Display => vec![PowerRequestDisplayRequired, PowerRequestSystemRequired],
            Wake::System => vec![PowerRequestSystemRequired],
        };
        let mut hold = Hold {
            request,
            kinds: Vec::new(),
        };
        for kind in kinds {
            unsafe { PowerSetRequest(request, kind) }?;
            hold.kinds.push(kind);
        }
        Ok(hold)
    }
}

impl Drop for Hold {
    fn drop(&mut self) {
        for kind in &self.kinds {
            if let Err(error) = unsafe { PowerClearRequest(self.request, *kind) } {
                tracing::warn!("failed to clear a power request: {error}");
            }
        }
        if let Err(error) = unsafe { CloseHandle(self.request) } {
            tracing::warn!("failed to close a power request: {error}");
        }
    }
}
