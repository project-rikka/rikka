use std::num::NonZeroU64;

use rikka_nt_abi::NtStatus;
use rikka_nt_kernel::subsystem::fill_random;
use rikka_nt_shared::Mutex;

#[derive(Clone, Copy, Debug)]
struct Grant {
    process: u32,
    key: NonZeroU64,
}

#[derive(Debug, Default)]
pub(crate) struct ShellAccess(Mutex<Option<Grant>>);

impl ShellAccess {
    pub(crate) fn grant(&self, process: u32) -> Result<NonZeroU64, NtStatus> {
        let mut granted = self.0.lock();
        if granted.is_some() {
            return Err(NtStatus::ACCESS_DENIED);
        }
        let mut bytes = [0; 8];
        fill_random(&mut bytes)?;
        let key = NonZeroU64::new(u64::from_ne_bytes(bytes)).unwrap_or(NonZeroU64::MAX);
        *granted = Some(Grant { process, key });
        Ok(key)
    }

    pub(crate) fn opens_with(&self, process: u32, key: u64) -> bool {
        let granted = *self.0.lock();
        granted.is_some_and(|grant| grant.process == process && grant.key.get() == key)
    }

    pub(crate) fn is_granted(&self) -> bool {
        self.0.lock().is_some()
    }

    pub(crate) fn is_of(&self, process: u32) -> bool {
        let granted = *self.0.lock();
        granted.is_some_and(|grant| grant.process == process)
    }

    pub(crate) fn forget_process(&self, process: u32) {
        let mut granted = self.0.lock();
        if granted.is_some_and(|grant| grant.process == process) {
            *granted = None;
        }
    }
}
